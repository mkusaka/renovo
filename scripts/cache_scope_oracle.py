#!/usr/bin/env python3
"""Review cache classification at the pinned and proposed Renovate revisions.

The probe uses only synthetic callback results and a disposable file cache. It
does not test or allow registry traffic. No cache is enabled in Renovo by this
comparison.
"""
import argparse
import json
import os
from pathlib import Path
import subprocess
import tarfile
from tempfile import TemporaryDirectory

from compare import REVISION as PINNED, load, require
from groups_oracle import verify
from nuget_lock_candidate_oracle import REVISION as CANDIDATE, verify_candidate

# A canonical public repository, normalized equivalents and unrelated inputs.
HELM = (
    ("https://charts.helm.sh/stable", True),
    ("https://charts.helm.sh/stable/", True),
    ("https://CHARTS.HELM.SH:443/stable", True),
    ("not-a-url", False),
    ("s3://fixture-bucket/charts", False),
    ("http://charts.helm.sh/stable", False),
    ("https://charts.example.invalid/stable", False),
    ("https://charts.helm.sh/other", False),
    ("https://synthetic-user@charts.helm.sh/stable", False),
    ("https://charts.helm.sh/stable?fixture=1", False),
    ("https://charts.helm.sh/stable#fixture", False),
    ("https://charts.helm.sh:444/stable", False),
)

PROBE = """
import {readFileSync} from 'node:fs';
import http from 'node:http';
import https from 'node:https';
import net from 'node:net';
import tls from 'node:tls';
import {syncBuiltinESMExports} from 'node:module';
const reject = () => { throw Error('network forbidden in cache comparison'); };
// Guard network entry points before importing the trusted, verified tree.
for (const [m, keys] of [[http,['request','get']], [https,['request','get']],
                         [net,['connect','createConnection']], [tls,['connect']]]) {
  for (const key of keys) m[key] = reject;
}
net.Socket.prototype.connect = reject;
globalThis.fetch = reject;
syncBuiltinESMExports();
const {GlobalConfig} = await import('./lib/config/global.ts');
const memory = await import('./lib/util/cache/memory/index.ts');
const cache = await import('./lib/util/cache/package/index.ts');
const {withCache} = await import('./lib/util/cache/package/with-cache.ts');
const {HelmDatasource} = await import('./lib/modules/datasource/helm/index.ts');
const {PythonVersionDatasource} = await import('./lib/modules/datasource/python-version/index.ts');
const {TerraformProviderDatasource} = await import('./lib/modules/datasource/terraform-provider/index.ts');
const {helm,candidate}=JSON.parse(readFileSync(0,'utf8'));
GlobalConfig.set({localDir:process.env.HOME,cachePrivatePackages:false});
memory.init();
await cache.init({cacheDir:process.env.HOME});
const result = {};
try {
  const chart = new HelmDatasource();
  let count=0;
  chart._getRepositoryData = async () => ({synthetic: ++count});
  const classify = candidate
    ? (await import('./lib/modules/datasource/helm/url.ts')).isPublicRepository
    : null;
  result.helm=[];
  for (const url of helm) {
    const before=count;
    const one=await chart.getRepositoryData(url);
    const two=await chart.getRepositoryData(url);
    if(one.synthetic!==before+1 || two.synthetic!==count) throw Error('cache entry mismatch');
    result.helm.push([count-before, classify ? classify(url) : null]);
  }

  // Observe the actual option selected by each upstream datasource call,
  // then invoke the original caching method with an inert fetch callback.
  const py = new PythonVersionDatasource();
  const tf = new TerraformProviderDatasource();
  const calls=[];
  for (const ds of [py,tf]) {
    const cached=ds.cached.bind(ds);
    ds.cached=(options,fn) => {
      calls.push([ds.id,options.public??null,options.fallback??false]);
      return cached(options,fn);
    };
  }
  if(py.supportsCustomRegistry('fixture')) throw Error('unexpected Python registry authority');
  const pyDefault=py.getDefaultRegistryUrls('fixture');
  if(pyDefault.length!==1 || !pyDefault[0].startsWith('https://'))
    throw Error('unexpected Python endpoint');
  const hit = {};
  const inert = key => async () => ({synthetic: key, count: hit[key]=(hit[key]??0)+1});
  py.fetchReleases=inert('python');
  tf.fetchReleases=inert('terraform');
  tf.fetchBuilds=inert('builds');
  tf.fetchProviderPackages=inert('packages');
  tf.fetchZipHashes=inert('zip');
  tf.fetchReleaseBackendIndex=inert('backend');
  const tfConfig={registryUrl:'https://registry.example.invalid',packageName:'fixture/provider'};
  const funcs=[()=>py.getReleases({registryUrl:pyDefault[0],packageName:'python'}),
               ()=>tf.getReleases(tfConfig),
               ()=>tf.getBuilds(tfConfig.registryUrl,tfConfig.packageName,'1.0.0'),
               ()=>tf.getProviderPackages(tfConfig.packageName,'1.0.0'),
               ()=>tf.getZipHashes('https://registry.example.invalid/checksums'),
               ()=>tf.getReleaseBackendIndex('terraform-provider-fixture','1.0.0')];
  for (const fn of funcs) {
    const first=await fn();
    const again=await fn();
    if (JSON.stringify(first)!==JSON.stringify(again) || first.count!==1)
      throw Error('unexpected callback reuse');
  }
  result.options=calls;
  result.callbacks=Object.values(hit);

  // The same logical cache key in different provider namespaces must not be
  // aliased. A private call cannot read or replace the public record when
  // cachePrivatePackages is disabled, even with an otherwise identical key.
  const a={namespace:'datasource-helm',key:'scope-fixture',public:true};
  const b={...a,namespace:'datasource-python-version'};
  const p={...a,public:false};
  result.isolation=[
    await withCache(a,()=>1),
    await withCache(b,()=>2),
    await withCache(p,()=>3),
    await withCache(p,()=>4),
    await withCache(a,()=>5),
    await withCache(b,()=>6),
  ];
} finally {
  await cache.cleanup({});
}
console.log(JSON.stringify(result));
"""


def expected(candidate):
    """Exact observations, including controls for omitted public flags."""
    helm = [[1 if (public or not candidate) else 2, public if candidate else None]
            for _, public in HELM]
    options = [
        ["python-version", True if candidate else None, True],
        ["terraform-provider", None, True],  # generic registry lookup
        ["terraform-provider", None, False],  # registry builds
        ["terraform-provider", True if candidate else None, False],
        ["terraform-provider", None, False],  # provider-supplied zip hash URL
        ["terraform-provider", True if candidate else None, False],
    ]
    return dict(helm=helm, options=[row for row in options for _ in range(2)],
                callbacks=[1] * 6, isolation=[1, 2, 3, 4, 1, 2])


def checked_report(report, *, candidate):
    # Exact types matter: JSON bool True is not a callback count of 1.
    require(json.dumps(report, sort_keys=True)
            == json.dumps(expected(candidate), sort_keys=True))
    return report


def capture(root, *, candidate):
    if candidate:
        verify_candidate(root)
    else:
        verify(root)
    with TemporaryDirectory() as home:
        proc = subprocess.run(
            ["node", "--permission", "--allow-fs-read=.",
             f"--allow-fs-read={home}", f"--allow-fs-write={home}",
             "--input-type=module", "-e", PROBE],
            cwd=root, input=json.dumps(dict(helm=[url for url, _ in HELM],
                                            candidate=candidate)).encode(),
            env={"PATH": os.environ["PATH"], "HOME": home,
                 "LOG_LEVEL": "fatal", "RENOVATE_X_IGNORE_RE2": "true"},
            capture_output=True, check=True, timeout=120,
        )
    return checked_report(load(proc.stdout), candidate=candidate)


def compare(pinned, candidate):
    first = capture(pinned, candidate=False)
    second = capture(candidate, candidate=True)
    return dict(pinned=PINNED, candidate=CANDIDATE,
                helm_cases=len(HELM), changed_helm_admission=sum(
                    a[0] != b[0] for a, b in zip(first["helm"], second["helm"], strict=True)),
                changed_explicit_policy_calls=sum(
                    a != b for a, b in zip(first["options"], second["options"], strict=True)),
                repeated_callback_controls=len(second["callbacks"]),
                isolation_controls=len(second["isolation"]))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("pinned", type=Path)
    parser.add_argument("candidate", type=Path)
    args = parser.parse_args()
    try:
        print(json.dumps(compare(args.pinned.resolve(strict=True),
                                 args.candidate.resolve(strict=True)), sort_keys=True))
    except (OSError, ValueError, KeyError, TypeError, tarfile.TarError,
            subprocess.SubprocessError):
        parser.exit(1, "Cache-scope reference comparison failed\n")


if __name__ == "__main__":
    main()
