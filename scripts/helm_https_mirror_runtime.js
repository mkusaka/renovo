// Trusted synthetic mirror runner. All execution is inside a bwrap mount,
// user/PID and fresh private loopback-only network namespace; no real host
// files, credentials, external DNS or registry are mounted.
"use strict";
const fs = require("node:fs");
const https = require("node:https");
const crypto = require("node:crypto");
const {execFile} = require("node:child_process");
const {promisify} = require("node:util");
const exec = promisify(execFile);
const check = (ok, detail = "fixture assertion") => { if (!ok) throw new Error(detail); };
const hash = bytes => crypto.createHash("sha256").update(bytes).digest("hex");
const row = (name, version, repository) => ({name, version, repository});
const port = 18443;
const repository = "https://charts.example.invalid:"+port+"/stable";
const target = "/stable/fixture-a-1.1.0.tgz";
const rootPath = "/fixture/project";
const requests = [];
let mode = "valid";
const cert = fs.readFileSync("/tls/cert.pem");
const key = fs.readFileSync("/tls/key.pem");
const entries = new Map([
  ["/stable/index.yaml", "/mirror/index.yaml"],
  ["/stable/fixture-a-1.0.0.tgz", "/mirror/fixture-a-1.0.0.tgz"],
  ["/stable/fixture-a-1.1.0.tgz", "/mirror/fixture-a-1.1.0.tgz"],
  ["/stable/fixture-b-2.0.1.tgz", "/mirror/fixture-b-2.0.1.tgz"],
]);

function isolatedPreflight() {
  check(process.version === "v24.22.3");
  for (const p of ["/workspace", "/home", "/root", "/var", "/etc/passwd", "/etc/resolv.conf"])
    check(!fs.existsSync(p), "unexpected host path");
  check(JSON.stringify(fs.readdirSync("/etc")) === JSON.stringify(["hosts"]));
  check(fs.readFileSync("/etc/hosts", "utf8") === "127.0.0.1 charts.example.invalid\n");
  for (const [index, name] of [[2, "net"], [3, "mnt"], [4, "pid"]])
    check(process.argv[index] !== fs.readlinkSync("/proc/self/ns/" + name), "namespace not isolated");
  const status = fs.readFileSync("/proc/self/status", "utf8");
  check(/^CapEff:\s*0+$/m.test(status) && /^NoNewPrivs:\s*1$/m.test(status));
  const dev = fs.readFileSync("/proc/net/dev", "utf8").split("\n").slice(2)
    .filter(Boolean).map(line => line.split(":")[0].trim());
  check(dev.length === 1 && dev[0] === "lo");
  check(fs.readFileSync("/proc/net/route", "utf8").trim().split("\n").filter(Boolean).length <= 1);
  const allowed = ["PATH","HOME","USER","XDG_CACHE_HOME","XDG_CONFIG_HOME","XDG_DATA_HOME",
    "HELM_CACHE_HOME","HELM_CONFIG_HOME","HELM_DATA_HOME","HELM_REPOSITORY_CONFIG",
    "HELM_REPOSITORY_CACHE","HELM_REGISTRY_CONFIG","KUBECONFIG","TMPDIR","PWD","GODEBUG"];
  check(Object.keys(process.env).every(x => allowed.includes(x)));
  for (const path of ["/tool/helm", "/etc/hosts", "/mirror/index.yaml", "/tls/key.pem", "/probe.js"]) {
    try { const fd=fs.openSync(path,"r+"); fs.closeSync(fd); check(false,"read-only path writable"); }
    catch(error) { check(["EROFS","EACCES","EPERM","ETXTBSY"].includes(error.code)); }
  }
  fs.writeFileSync("/fixture/isolation-probe", "private", {flag:"wx"});
  fs.unlinkSync("/fixture/isolation-probe");
}

const server = https.createServer({cert,key}, (req,res) => {
  const logical = req.url;
  check(typeof logical === "string");
  requests.push({path:logical,method:req.method,mode});
  const path = entries.get(logical);
  if (!path || !["GET","HEAD"].includes(req.method)) {
    res.writeHead(404).end("unexpected fixture request");
    return;
  }
  if (logical === target && mode === "missing") {
    res.writeHead(404).end("synthetic missing chart");
    return;
  }
  const replacement = logical === target && mode === "wrong_hash" ? "/mirror/wrong-hash.tgz" :
    logical === target && mode === "wrong_version" ? entries.get("/stable/fixture-a-1.0.0.tgz") : path;
  const body = fs.readFileSync(replacement);
  res.writeHead(200,{"Content-Length":body.length,
    "Content-Type":logical.endsWith(".yaml")?"application/x-yaml":"application/gzip"});
  res.end(req.method==="HEAD"?undefined:body);
});

function serverCheck() {
  return new Promise((resolve,reject)=>{
    const req=https.get({hostname:"127.0.0.1",port,servername:"charts.example.invalid",
      path:"/stable/index.yaml",ca:cert,rejectUnauthorized:true,timeout:5000},res=>{
      const chunks=[];
      res.on("data",c=>chunks.push(c));
      res.on("end",()=>{
        try {
          check(res.statusCode===200 && Buffer.concat(chunks).equals(fs.readFileSync("/mirror/index.yaml")),
                "private TLS preflight response mismatch");
          resolve();
        } catch(error) {reject(error);}
      });
    });
    req.on("error",reject);
    req.on("timeout",()=>req.destroy(new Error("private TLS preflight timeout")));
  });
}

async function helm(...args) {
  try {
    const {stdout,stderr}=await exec("/tool/helm",args,{cwd:"/fixture",
      env:process.env,timeout:20000,maxBuffer:1024*1024,encoding:"utf8"});
    return {code:0,stdout,stderr};
  } catch(error) {
    check(Number.isInteger(error.code),"Helm command unavailable or timed out");
    return {code:error.code,stdout:error.stdout??"",stderr:error.stderr??""};
  }
}
function success(result) {
  check(result.code===0, "Helm synthetic command failed: "+result.stderr);
}
function chart(deps) {
  let result="apiVersion: v2\nname: fixture-root\nversion: 0.1.0\ndependencies:\n";
  for (const dep of deps) result +=
    "  - name: "+dep.name+"\n    version: "+dep.version+"\n    repository: "+dep.repository+"\n";
  return result;
}
function parseLock(text) {
  const lines=text.trimEnd().split("\n");
  check(lines.shift()==="dependencies:");
  const rows=[];
  let digest=null,generated=null;
  for(const line of lines) {
    if(line.startsWith("- name: ")) {
      check(digest===null&&generated===null);
      rows.push({name:line.slice(8)});
    } else if(line.startsWith("  ")) {
      const match=/^  (repository|version): (.+)$/.exec(line);
      check(match&&rows.length&&digest===null&&generated===null&&!Object.hasOwn(rows.at(-1),match[1]));
      rows.at(-1)[match[1]]=match[2];
    } else if(line.startsWith("digest: ")) {
      check(digest===null&&generated===null);
      digest=line.slice(8);
    } else if(line.startsWith("generated: ")) {
      check(digest!==null&&generated===null);
      generated=line.slice(11);
      check(generated.startsWith('"')&&generated.endsWith('"'));
    } else check(false,"unsupported actual lock format");
  }
  check(rows.length===2&&digest!==null&&generated!==null&&rows.every(x=>Object.keys(x).length===3));
  return {rows:rows.map(x=>row(x.name,x.version,x.repository)),digest};
}
function lockCheck(path,deps) {
  const raw=fs.readFileSync(path+"/Chart.lock","utf8");
  const actual=parseLock(raw);
  check(JSON.stringify(actual.rows)===JSON.stringify(deps));
  const wanted="sha256:"+hash(JSON.stringify([deps,deps]));
  check(actual.digest===wanted);
  return raw;
}
function archiveCheck(path,deps) {
  const directory=path+"/charts";
  if (!fs.existsSync(directory)) return false;
  const wanted=deps.map(x=>x.name+"-"+x.version+".tgz").sort();
  const observed=fs.readdirSync(directory).sort();
  if (JSON.stringify(wanted)!==JSON.stringify(observed)) return false;
  for(const name of wanted) {
    const item=directory+"/"+name;
    if (!fs.lstatSync(item).isFile() ||
        hash(fs.readFileSync(item))!==hash(fs.readFileSync("/mirror/"+name))) return false;
  }
  return true;
}
function negativeFixture(name,source,lock) {
  const folder="/fixture/"+name;
  fs.mkdirSync(folder);
  fs.writeFileSync(folder+"/Chart.yaml",source);
  fs.writeFileSync(folder+"/Chart.lock",lock);
  return folder;
}

async function main() {
  isolatedPreflight();
  await new Promise((resolve,reject)=>{
    server.once("error",reject);
    server.listen(port,"127.0.0.1",resolve);
  });
  try {
    check(server.address().address==="127.0.0.1" && server.address().port===port);
    await serverCheck();
    check(requests.length===1&&requests[0].path==="/stable/index.yaml");
    requests.length=0;
    const version=await helm("version","--short");
    success(version); check(version.stdout.trim().startsWith("v3.19.0+"));
    success(await helm("repo","add","fixture",repository,"--ca-file","/tls/cert.pem"));
    check(requests.some(v=>v.path==="/stable/index.yaml"));
    fs.mkdirSync(rootPath);
    const old=[row("fixture-a","1.0.0",repository),row("fixture-b","2.0.1",repository)];
    const updated=[row("fixture-a","1.1.0",repository),old[1]];
    fs.writeFileSync(rootPath+"/Chart.yaml",chart(old));
    success(await helm("dependency","update","--skip-refresh",rootPath));
    const oldLock=lockCheck(rootPath,old);
    check(archiveCheck(rootPath,old));
    success(await helm("dependency","build","--skip-refresh",rootPath));
    check(lockCheck(rootPath,old)===oldLock&&archiveCheck(rootPath,old));
    fs.writeFileSync("/fixture/old-chart.yaml",chart(old));
    fs.writeFileSync("/fixture/old-lock.yaml",oldLock);
    fs.writeFileSync(rootPath+"/Chart.yaml",chart(updated));
    const previous=requests.length;
    const stale=await helm("dependency","build","--skip-refresh",rootPath);
    check(stale.code!==0&&stale.stderr.includes("out of sync")&&requests.length===previous);
    check(fs.readFileSync(rootPath+"/Chart.lock","utf8")===oldLock&&archiveCheck(rootPath,old));
    success(await helm("dependency","update","--skip-refresh",rootPath));
    const newLock=lockCheck(rootPath,updated);
    check(newLock!==oldLock&&archiveCheck(rootPath,updated));
    success(await helm("dependency","build","--skip-refresh",rootPath));
    check(lockCheck(rootPath,updated)===newLock&&archiveCheck(rootPath,updated));
    fs.writeFileSync("/fixture/new-chart.yaml",chart(updated));
    fs.writeFileSync("/fixture/new-lock.yaml",newLock);
    const negatives={};
    for(const kind of ["missing","wrong_hash","wrong_version"]) {
      const folder=negativeFixture(kind,chart(updated),newLock);
      mode=kind;
      const start=requests.length;
      const actual=await helm("dependency","build","--skip-refresh",folder);
      const relevant=requests.slice(start);
      check(relevant.some(v=>v.path===target&&v.mode===kind),"negative target was not actually requested");
      check(fs.readFileSync(folder+"/Chart.yaml","utf8")===chart(updated));
      check(fs.readFileSync(folder+"/Chart.lock","utf8")===newLock);
      const byteMatch=archiveCheck(folder,updated);
      if(kind==="missing") check(actual.code!==0,"missing chart unexpectedly succeeded");
      // A runtime success is not evidence of artifact authenticity.
      // The independent exact source archive comparison always rejects
      // the deliberately substituted or absent selected artifact.
      check(actual.code!==0 || !byteMatch,"negative independent comparison unexpectedly accepted");
      negatives[kind]={helm_exit:actual.code,exact_archive_match:byteMatch,independent_hold:1};
    }
    check(requests.every(v=>entries.has(v.path)&&["GET","HEAD"].includes(v.method)));
    console.log(JSON.stringify({private_tls_preflight:1,repo_add:1,updates:2,locked_builds:2,
      exact_archive_sets:4,stale_digest_hold:1,stale_network_requests:0,negative:negatives,
      fixture_requests:requests.length,external_registry_requests:0,cluster_actions:0}));
  } finally {
    server.close();
  }
}
main().catch(error=>{console.error(String(error));server.close();process.exitCode=1;});
