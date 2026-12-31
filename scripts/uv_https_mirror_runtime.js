// Fixed inert uv solver witness. This entire program runs inside a private
// capability-dropped user/PID/mount and fresh loopback-only network namespace.
"use strict";
const fs = require("node:fs");
const https = require("node:https");
const {execFile} = require("node:child_process");
const {promisify} = require("node:util");
const exec = promisify(execFile);
const check = (ok, msg = "fixture assertion") => { if (!ok) throw Error(msg); };
const host = "wheels.example.invalid";
const port = 18443;
const pkg = "renovo-example-leaf";
const repo = `https://${host}:${port}/simple`;
const cert = fs.readFileSync("/tls/cert.pem");
const ca = fs.readFileSync("/tls/ca.pem");
const key = fs.readFileSync("/tls/key.pem");
const requests = [];
const files = new Map([
  ["/simple/", ["/mirror/root.html","text/html; charset=utf-8"]],
  [`/simple/${pkg}/`, ["/mirror/index.html","text/html; charset=utf-8"]]
]);
for (const version of ["1.0.0","1.1.0"]) {
  for (const tags of ["py3-none-any", "cp312-cp312-manylinux_2_17_x86_64", "cp312-cp312-win_amd64"]) {
    const name=`renovo_example_leaf-${version}-${tags}.whl`;
    files.set(`/packages/${name}`, [`/mirror/${name}`, "application/octet-stream"]);
  }
}
function preflight() {
  check(process.version === "v24.22.3","fixed Node");
  for (const p of ["/workspace", "/home", "/root", "/var", "/etc/passwd",
                   "/etc/resolv.conf", "/etc/ssl", "/usr/share/ca-certificates"])
    check(!fs.existsSync(p),"unexpected host path");
  check(JSON.stringify(fs.readdirSync("/etc")) === '["hosts"]');
  check(fs.readFileSync("/etc/hosts","utf8") === `127.0.0.1 ${host}\n`);
  check(fs.readdirSync("/python/lib/python3.12/site-packages").length===0,"site-packages visible");
  check(fs.readdirSync("/tls").sort().join(",")==="ca.pem,cert.pem,key.pem"&&!fs.existsSync("/ca-build"));
  for (const [index,name] of [[2,"net"],[3,"mnt"],[4,"pid"]])
    check(process.argv[index] !== fs.readlinkSync("/proc/self/ns/"+name),"namespace not isolated");
  const status=fs.readFileSync("/proc/self/status","utf8");
  check(/^CapEff:\s*0+$/m.test(status)&&/^NoNewPrivs:\s*1$/m.test(status));
  const dev=fs.readFileSync("/proc/net/dev","utf8").split("\n").slice(2)
    .filter(Boolean).map(line=>line.split(":")[0].trim());
  check(dev.length===1&&dev[0]==="lo");
  check(fs.readFileSync("/proc/net/route","utf8").trim().split("\n").filter(Boolean).length<=1);
  const allowed=["PATH","HOME","USER","TMPDIR","PWD","UV_CACHE_DIR","UV_NO_CONFIG",
    "UV_NO_PYTHON_DOWNLOADS","UV_HTTP_RETRIES","UV_HTTP_TIMEOUT","UV_NO_PROGRESS",
    "SSL_CERT_FILE","GIT_CONFIG_NOSYSTEM","GIT_TERMINAL_PROMPT","PYTHONNOUSERSITE",
    "PYTHONDONTWRITEBYTECODE"];
  check(Object.keys(process.env).every(key=>allowed.includes(key)));
  check(process.env.SSL_CERT_FILE==="/tls/ca.pem");
  for(const path of ["/tool/uv","/runtime/node","/python/bin/python3.12",
                     "/python/lib/python3.12/os.py","/mirror/index.html","/tls/cert.pem","/tls/ca.pem"]) {
    try {const fd=fs.openSync(path,"r+");fs.closeSync(fd);check(false,"writable trusted mount");}
    catch(e) {check(["EROFS","EACCES","EPERM","ETXTBSY"].includes(e.code));}
  }
}
const server=https.createServer({cert,key},(req,res)=>{
  const allowed=files.get(req.url);
  const valid=allowed&&["GET","HEAD"].includes(req.method)&&
      req.headers.host===`${host}:${port}`&&!req.headers.authorization&&!req.headers.cookie;
  requests.push({path:req.url,method:req.method,range:req.headers.range!==undefined,valid:!!valid});
  if(!valid){res.writeHead(404).end();return;}
  const [filename,type]=allowed;
  const bytes=fs.readFileSync(filename);
  let start=0,end=bytes.length-1,status=200;
  const headers={"Content-Type":type,"Accept-Ranges":"bytes","Connection":"close",
                 "Cache-Control":"no-store"};
  if(req.headers.range!==undefined) {
    const match=/^bytes=(\d*)-(\d*)$/.exec(req.headers.range);
    if(!match||(!match[1]&&!match[2])) {res.writeHead(416,{"Content-Range":`bytes */${bytes.length}`}).end();return;}
    if(match[1]) {
      start=Number(match[1]);
      if(match[2])end=Math.min(Number(match[2]),end);
    } else {
      start=Math.max(0,bytes.length-Number(match[2]));
    }
    if(!Number.isSafeInteger(start)||!Number.isSafeInteger(end)||start<0||start>end||start>=bytes.length) {
      res.writeHead(416,{"Content-Range":`bytes */${bytes.length}`}).end();return;
    }
    status=206;headers["Content-Range"]=`bytes ${start}-${end}/${bytes.length}`;
  }
  headers["Content-Length"]=end-start+1;
  res.writeHead(status,headers).end(req.method==="GET"?bytes.subarray(start,end+1):undefined);
});
function tlsPreflight() {
  return new Promise((resolve,reject)=>{
    const req=https.get(`${repo}/${pkg}/`,{ca,timeout:5000},res=>{
      const data=[];
      res.on("data",blob=>data.push(blob));
      res.on("end",()=>{
        try {check(res.statusCode===200&&Buffer.concat(data).equals(fs.readFileSync("/mirror/index.html")));resolve();}
        catch(e){reject(e);}
      });
    });
    req.on("error",reject);req.on("timeout",()=>req.destroy(Error("TLS preflight timeout")));
  });
}
async function run(file,args,cwd,env=process.env) {
  try {
    const result=await exec(file,args,{cwd,env,timeout:18000,maxBuffer:1024*1024});
    return {code:0,stdout:result.stdout,stderr:result.stderr};
  } catch(e) {
    check(Number.isInteger(e.code),String(e));
    return {code:e.code,stdout:e.stdout,stderr:e.stderr};
  }
}
const uv=(args,cwd,env)=>run("/tool/uv",args,cwd,env);
function success(result) {check(result.code===0,result.stderr+" "+result.stdout);}
function manifest(version) {
  return `[project]\nname = "fixture-root"\nversion = "0.1.0"\nrequires-python = ">=3.12,<3.13"\n`+
    `dependencies = ["${pkg}==${version}"]\n[tool.uv]\npackage = false\n`;
}
function args(...rest) {return ["lock","--default-index",repo,"--no-config","--no-sources",
  "--no-build","--no-managed-python","--no-python-downloads","--python","/python/bin/python3.12",
  "--no-cache","--no-progress","--system-certs","--color","never",...rest];}
async function main() {
  preflight();
  const py=await run("/python/bin/python3.12",["-I","-B","-S","-c",
    "import sys,sysconfig,json; print('.'.join(map(str,sys.version_info[:3])))"],"/fixture");
  success(py);check(py.stdout.trim()==="3.12.16","reference Python version");
  const version=await uv(["--version"],"/fixture");
  success(version);check(version.stdout.startsWith("uv 0.13.15 "));
  await new Promise((resolve,reject)=>{server.once("error",reject);server.listen(port,"127.0.0.1",resolve);});
  try {
    check(server.address().address==="127.0.0.1"&&server.address().port===port);
    await tlsPreflight();check(requests.length===1&&requests[0].valid);requests.length=0;
    const untrusted="/fixture/untrusted";
    fs.mkdirSync(untrusted);fs.writeFileSync(`${untrusted}/pyproject.toml`,manifest("1.0.0"));
    const noCa={...process.env};delete noCa.SSL_CERT_FILE;
    const unknown=await uv(args(),untrusted,noCa);
    check(unknown.code!==0&&/certificate|tls|issuer/i.test(unknown.stderr+unknown.stdout),
          "untrusted synthetic CA was not independently rejected: "+unknown.stderr);
    check(requests.length===0&&!fs.existsSync(`${untrusted}/uv.lock`));
    const folder="/fixture/project";fs.mkdirSync(folder);
    const source=`${folder}/pyproject.toml`,lock=`${folder}/uv.lock`;
    let original=null,staleRequests=0;
    for(const [side,version] of [["old","1.0.0"],["new","1.1.0"]]) {
      fs.writeFileSync(source,manifest(version));
      if(original!==null) {
        const count=requests.length;
        const stale=await uv(args("--locked"),folder);
        check(stale.code!==0&&fs.readFileSync(lock,"utf8")===original,"stale lock was not preserved");
        staleRequests=requests.length-count;
      }
      success(await uv(args(),folder));
      const body=fs.readFileSync(lock,"utf8");
      const repeat=await uv(args("--locked"),folder);success(repeat);
      check(fs.readFileSync(lock,"utf8")===body&&fs.readFileSync(source,"utf8")===manifest(version));
      check(!fs.existsSync(`${folder}/.venv`));
      if(original===null)original=body;else check(original!==body);
      fs.writeFileSync(`/fixture/${side}-manifest.toml`,manifest(version));
      fs.writeFileSync(`/fixture/${side}-lock.toml`,body);
    }
    check(requests.length>0&&requests.every(r=>r.valid),"unexpected private index request: "+JSON.stringify(requests));
    check(requests.some(r=>r.path===`/simple/${pkg}/`)&&
          requests.some(r=>r.path.startsWith("/packages/")),"actual package/index request missing");
    console.log(JSON.stringify({private_tls_preflight:1,untrusted_ca_hold:1,untrusted_ca_http_requests:0,
      python_version:py.stdout.trim(),updates:2,locked_repeats:2,stale_locked_hold:1,
      stale_network_requests:staleRequests,fixture_requests:requests.length,
      fixture_range_requests:requests.filter(r=>r.range).length,
      fixture_archive_paths:[...new Set(requests.filter(r=>r.path.startsWith("/packages/")).map(r=>r.path))].sort(),
      external_registry_requests:0,installs:0,builds:0}));
  } finally {server.close();}
}
main().catch(error=>{console.error(String(error));server.close();process.exitCode=1;});
