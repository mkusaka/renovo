#!/usr/bin/env python3
"""Source-only pinned Conan identity, registry routing and cache-key audit.

All recipe references, response bodies and registry URLs are synthetic.
The pinned datasource's transport and cache storage are stubbed before its
actual getReleases/getDigest are invoked. Actual schemas, routing,
filtering and key generation are retained; no network/solver is allowed.
This is not evidence of a native Conan lookup implementation.
"""
import argparse
import json
import os
from pathlib import Path
import subprocess

from compare import load, require
from groups_oracle import verify

DEFAULT="https://center2.conan.io/"
PRIVATE="https://conan.invalid/fixture/"
MANIFEST="""[requires]
widget/1.2.3
widget/1.2.4@_/_
widget/1.2.3@alice
widget/1.2.3@alice/stable
widget/1.2.3#0123456789abcdef0123456789abcdef
widget/[>=1.2.3 <2.0.0]
[build_requires]
tool/1.0.0@ci/testing
"""
YAML="""versions:
  "1.2.3":
    folder: all
  "1.4.0":
    folder: all
  "2.0.0":
    folder: all
"""
RESULTS={"results":[
    "widget/1.2.3@_/_",
    "widget/2.0.0@_/_",
    "widget/7.0.0@alice/_",
    "widget/8.0.0@alice/stable",
    "widget/9.0.0@alice/testing",
    # The query URL names widget. The fixed datasource only filters
    # channel after decoding; a dishonest mixed-name response is important
    # to distinguish from an ordinary correctly scoped response.
    "other/99.0.0@alice/stable",
    "widget/88.0.0",
]}
REVISIONS={"revisions":[{"revision":"1"*32,"time":"2026-01-01T00:00:00Z"},
                         {"revision":"2"*32,"time":"2025-01-01T00:00:00Z"}]}

PROBE=r"""
import {readFileSync} from 'node:fs';
import {ConanDatasource} from './lib/modules/datasource/conan/index.ts';
import {getConanPackage} from './lib/modules/datasource/conan/common.ts';
import {extractPackageFile} from './lib/modules/manager/conan/extract.ts';
import {api} from './lib/modules/versioning/conan/index.ts';
const data = JSON.parse(readFileSync(0,'utf8'));
const ds=new ConanDatasource();
let http=[],cache=[];
ds.cached=async (options, callback)=>{
  cache.push({key:options.key,fallback:options.fallback});
  return await callback({});
};
ds.githubHttp.getText=async (url,options)=>{
  http.push({kind:'yaml',url,method:options.method,accept:options.headers?.accept});
  if (!url.endsWith('/recipes/widget/config.yml')) throw Error('unexpected fixture YAML route');
  return {body:data.yaml,headers:{}};
};
// The real getJson -> requestJson -> schema.parseAsync still executes.
ds.http.requestJsonUnsafe=async (method,options)=>{
  http.push({kind:'json',url:options.url,method});
  if (options.url.endsWith('/v2/conans/search?q=widget')) return {body:structuredClone(data.results),headers:{}};
  if (options.url.endsWith('/0.0.1/_/_/revisions')) return {body:{revisions:[]},headers:{}};
  if (options.url.endsWith('/revisions')) return {body:structuredClone(data.revisions),headers:{}};
  throw Error('unexpected fixture JSON route');
};
const extracted=extractPackageFile(data.manifest).deps.map(dep=>{
  const identity=getConanPackage(dep.packageName);
  return {short:dep.depName,full:dep.packageName,current:dep.currentValue,
    type:dep.depType,replace:dep.replaceString,digest:dep.currentDigest??null,
    template:dep.autoReplaceStringTemplate??null,
    registryName:identity.conanName,channel:identity.userAndChannel};
});
const rows=[];
for(const req of data.queries) {
  http=[];cache=[];
  const config={packageName:req.package,registryUrl:req.registry};
  const result=req.kind==='releases'
      ? await ds.getReleases(config)
      : await ds.getDigest(config,req.value);
  rows.push({name:req.name,result,http,cache});
}
console.log(JSON.stringify({defaults:ds.getDefaultRegistryUrls('widget'),strategy:ds.registryStrategy,
  extracted,rows,exactVersion:{valid:api.isVersion('1.2.3'),
    next:api.getNewValue({currentValue:'1.2.3',newVersion:'1.4.0'})}}));
"""


def queries():
    rows=[]
    def add(name,kind,registry,package,value=None):
        row=dict(name=name,kind=kind,registry=registry,package=package)
        if value is not None:
            row["value"]=value
        rows.append(row)
    add("default","releases",DEFAULT,"widget/1.2.3@_/_")
    add("default-no-slash","releases",DEFAULT.rstrip("/"),"widget/1.2.3@_/_")
    add("default-named-channel","releases",DEFAULT,"widget/1.2.3@alice/stable")
    add("private-default","releases",PRIVATE,"widget/1.2.3@_/_")
    add("private-default-other-current","releases",PRIVATE,"widget/1.2.4@_/_")
    add("private-user-only","releases",PRIVATE,"widget/1.2.3@alice/_")
    add("private-stable","releases",PRIVATE,"widget/1.2.3@alice/stable")
    add("private-testing","releases",PRIVATE,"widget/1.2.3@alice/testing")
    add("digest-default","digest",PRIVATE,"widget/1.2.3@_/_","2.0.0")
    add("digest-channel","digest",PRIVATE,"widget/1.2.3@alice/stable","8.0.0")
    add("digest-other-current","digest",PRIVATE,"widget/1.2.4@_/_","2.0.0")
    add("digest-missing-new-value","digest",PRIVATE,"widget/1.2.3@_/_")
    add("digest-empty","digest",PRIVATE,"widget/1.2.3@_/_","0.0.1")
    return rows


def expected():
    dependencies=[
        ("widget","1.2.3","_/_","widget/1.2.3","requires",None),
        ("widget","1.2.4","_/_","widget/1.2.4@_/_","requires",None),
        ("widget","1.2.3","alice/_","widget/1.2.3@alice","requires",None),
        ("widget","1.2.3","alice/stable","widget/1.2.3@alice/stable","requires",None),
        ("widget","1.2.3","_/_","widget/1.2.3#0123456789abcdef0123456789abcdef","requires","0123456789abcdef0123456789abcdef"),
        ("widget","[>=1.2.3 <2.0.0]","_/_","widget/[>=1.2.3 <2.0.0]","requires",None),
        ("tool","1.0.0","ci/testing","tool/1.0.0@ci/testing","build_requires",None),
    ]
    extracted=[dict(short=name,full=f"{name}/{current}@{channel}",current=current,type=kind,
                    replace=replace,digest=digest,
                    template="{{depName}}/{{newValue}}@_/_{{#if newDigest}}#{{newDigest}}{{/if}}" if digest else None,
                    registryName=name,channel=channel)
               for name,current,channel,replace,kind,digest in dependencies]
    rows=[]
    for req in queries():
        package,registry=req["package"],req["registry"]
        channel=package.split("@")[1]
        if req["kind"]=="releases":
            key=f"getReleases:{registry}:{package}"
            if registry.rstrip("/")==DEFAULT.rstrip("/"):
                if channel!="_/_":
                    result,http=None,[]
                else:
                    result={"releases":[{"version":v} for v in ["1.2.3","1.4.0","2.0.0"]]}
                    http=[dict(kind="yaml",url="https://api.github.com/repos/conan-io/conan-center-index/contents/recipes/widget/config.yml",
                               method="get",accept="application/vnd.github.v3.raw")]
            else:
                versions={"_/_":["1.2.3","2.0.0"],"alice/_":["7.0.0"],
                          "alice/stable":["8.0.0","99.0.0"],"alice/testing":["9.0.0"]}[channel]
                result={"releases":[{"version":v} for v in versions]}
                http=[dict(kind="json",url=PRIVATE+"v2/conans/search?q=widget",method="get")]
        else:
            value=req.get("value")
            key=f"getDigest:{registry}:{package}:{value or ''}"
            if value is None:
                result,http=None,[]
            else:
                result=None if value=="0.0.1" else "1"*32
                http=[dict(kind="json",url=PRIVATE+f"v2/conans/widget/{value}/{channel}/revisions",method="get")]
        rows.append(dict(name=req["name"],result=result,http=http,cache=[dict(key=key,fallback=True)]))
    return dict(defaults=[DEFAULT],strategy="merge",extracted=extracted,rows=rows,
                exactVersion=dict(valid=True,next="1.4.0"))


def capture(root):
    verify(root)
    proc=subprocess.run(["node","--permission","--allow-fs-read=.",
                         "--input-type=module","-e",PROBE],cwd=root,
                        env={"PATH":os.environ["PATH"],"LOG_LEVEL":"fatal","RENOVATE_X_IGNORE_RE2":"true"},
                        input=json.dumps(dict(manifest=MANIFEST,yaml=YAML,results=RESULTS,
                                              revisions=REVISIONS,queries=queries())).encode(),
                        capture_output=True,check=True,timeout=120)
    result=load(proc.stdout)
    return result


def legacy(binary):
    def run(args,raw):
        return subprocess.run([binary,*args],env={},input=raw.encode(),capture_output=True,timeout=30)
    simple=json.dumps({"results":["widget/1.2.3@_/_","widget/2.0.0@_/_"]})
    ok=run(["releases-for","conan","widget"],simple)
    require(ok.returncode==0 and not ok.stderr and json.loads(ok.stdout)==["1.2.3","2.0.0"])
    # Explicitly record the existing fail-closed limitations. This is not
    # a comparison failure or evidence the new mode has been implemented.
    for args,raw in [
        (["releases-for","conan","widget/1.2.3@_/_"],simple),
        (["releases-for","conan","widget"],json.dumps(RESULTS)),
        (["releases-for","conan","widget"],YAML),
    ]:
        result=run(args,raw)
        require(result.returncode!=0 and not result.stdout)
    return dict(unqualified_legacy=1,full_identity_or_mixed_channel_or_yaml_held=3)


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("root",type=Path,help="Prepared pinned Renovate source")
    p.add_argument("--legacy-binary",type=Path,help="Optional previous native comparison")
    args=p.parse_args()
    try:
        result=capture(args.root.resolve(strict=True))
        require(result==expected())
        output=dict(reference=result)
        if args.legacy_binary:
            output["legacy"]=legacy(args.legacy_binary.resolve(strict=True))
        print(json.dumps(output,sort_keys=True))
    except (OSError,ValueError,TypeError,KeyError,subprocess.SubprocessError):
        p.exit(1,"Conan identity reference audit failed\n")


if __name__=="__main__":
    main()
