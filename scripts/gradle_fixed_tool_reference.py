"""Fixed tool archive metadata and verification for a proposed Gradle witness.

No tool startup, extraction into the user environment, package install,
maintainer script, configuration or runner change. Fetch is not implemented
here: caller must separately approve and obtain the exact pinned artifacts.
"""
import argparse
import hashlib
import json
from pathlib import Path, PurePosixPath
import stat
import zipfile
import tarfile
import posixpath

GRADLE_VERSION="8.14.3"
GRADLE_NAME="gradle-8.14.3-bin.zip"
GRADLE_URL="https://services.gradle.org/distributions/"+GRADLE_NAME
GRADLE_SHA="bd71102213493060956ec229d946beee57158dbd89d0e62b91bca0fa2c5f3531"
GRADLE_CAP=160*1024*1024
GRADLE_EXPANDED_CAP=512*1024*1024
JDK_VERSION="21.0.13.1+2-1~deb13u1"
DEBIAN_PATH="https://security.debian.org/debian-security/pool/updates/main/o/openjdk-21/"
JRE_NAME=f"openjdk-21-jre-headless_{JDK_VERSION}_amd64.deb"
JDK_NAME=f"openjdk-21-jdk-headless_{JDK_VERSION}_amd64.deb"
JRE_SIZE=41995564
JDK_SIZE=83190360
JRE_SHA="f4d7e580da7140d3d82c6a43602aed6111839c35b76ffe2dab4a09cfcbf8aa1c"
JDK_SHA="25eb699c7897c0cd4c03460723c0e7d0b5a0faeb762628fce069bc452c1567d0"
PORTABLE_VERSION="21.0.13.1.2"
PORTABLE_ROOT=f"amazon-corretto-{PORTABLE_VERSION}-linux-x64"
PORTABLE_URL=f"https://corretto.aws/downloads/resources/{PORTABLE_VERSION}/{PORTABLE_ROOT}.tar.gz"
PORTABLE_SIZE=209273107
PORTABLE_SHA="2aaa2a9a43143b20ff0b28c8d0da27407b97dc40b160d9a2f60a26965815e948"
PORTABLE_EXPANDED_CAP=768*1024*1024


def require(condition):
    if not condition:
        raise ValueError("fixed Gradle/JDK artifact identity or layout mismatch")


def archive_sha(path,expected,limit,exact=None):
    require(path.is_file() and not path.is_symlink())
    size=path.stat().st_size
    require(0<size<=limit and (exact is None or size==exact))
    with path.open("rb") as source:
        actual=hashlib.file_digest(source,"sha256").hexdigest()
    require(actual==expected)
    return dict(size=size,sha256=actual)


def gradle_inventory(path):
    report=archive_sha(path,GRADLE_SHA,GRADLE_CAP)
    root="gradle-"+GRADLE_VERSION
    seen=set();folded=set();expanded=0;files=[]
    with zipfile.ZipFile(path) as archive:
        require(0<len(archive.infolist())<=4096)
        for entry in archive.infolist():
            name=entry.filename
            require(0<len(name)<=512 and "\\" not in name and not name.startswith("/")
                    and name.isascii() and not any(ord(c)<32 for c in name))
            parts=name.rstrip("/").split("/")
            require(parts[0]==root and all(p not in ("",".","..") for p in parts))
            normalized=str(PurePosixPath(*parts))
            require(normalized not in seen and normalized.casefold() not in folded)
            seen.add(normalized);folded.add(normalized.casefold())
            mode=entry.external_attr>>16
            require(not entry.flag_bits&1 and stat.S_IFMT(mode) in
                    (0,stat.S_IFREG,stat.S_IFDIR))
            if entry.is_dir():
                require(entry.file_size==0 and stat.S_IFMT(mode) in (0,stat.S_IFDIR))
                continue
            require(stat.S_IFMT(mode) in (0,stat.S_IFREG) and len(parts)>=2)
            expanded+=entry.file_size
            require(expanded<=GRADLE_EXPANDED_CAP)
            with archive.open(entry) as stream:
                digest=hashlib.file_digest(stream,"sha256").hexdigest()
            files.append([normalized,entry.file_size,digest,mode&0o777])
    required=[f"{root}/bin/gradle",f"{root}/lib/gradle-launcher-{GRADLE_VERSION}.jar"]
    require(all(any(row[0]==name for row in files) for name in required))
    report.update(files=len(files),expanded_bytes=expanded,
                  inventory_sha256=hashlib.sha256(json.dumps(sorted(files),separators=(",",":")).encode()).hexdigest())
    return report


def portable_inventory(path):
    """Verify a distinct official Java tool archive; do not extract or start it."""
    report=archive_sha(path,PORTABLE_SHA,PORTABLE_SIZE,PORTABLE_SIZE)
    entries={};folded=set();expanded=0
    with tarfile.open(path,mode="r|gz") as archive:
        for entry in archive:
            name=entry.name
            require(len(entries)<8192 and 0<len(name)<=512 and name.isascii()
                    and not any(ord(c)<32 for c in name) and "\\" not in name
                    and not name.startswith("/"))
            parts=name.rstrip("/").split("/")
            require(parts[0]==PORTABLE_ROOT and all(p not in ("",".","..") for p in parts))
            canonical=posixpath.join(*parts)
            require(canonical not in entries and canonical.casefold() not in folded)
            folded.add(canonical.casefold())
            if entry.isdir():
                require(entry.size==0);entries[canonical]=("directory",);continue
            if entry.issym() or entry.islnk():
                require(entry.size==0 and entry.linkname.isascii() and not entry.linkname.startswith("/")
                        and "\\" not in entry.linkname and not any(ord(c)<32 for c in entry.linkname))
                target=posixpath.normpath(posixpath.join(posixpath.dirname(canonical),entry.linkname)
                                          if entry.issym() else entry.linkname)
                require(target.startswith(PORTABLE_ROOT+"/"))
                entries[canonical]=("link",target);continue
            require(entry.isfile() and 0<=entry.size<=PORTABLE_EXPANDED_CAP and len(parts)>=2)
            expanded+=entry.size;require(expanded<=PORTABLE_EXPANDED_CAP)
            stream=archive.extractfile(entry);require(stream is not None)
            with stream:
                digest=hashlib.file_digest(stream,"sha256").hexdigest()
            entries[canonical]=("file",entry.size,digest,entry.mode&0o777)
    # Each path link must resolve within the archive, never to local
    # configuration, and cannot be an ancestor of another entry.
    for name,row in entries.items():
        parent=posixpath.dirname(name)
        while parent and parent!=PORTABLE_ROOT:
            require(parent not in entries or entries[parent][0]=="directory")
            parent=posixpath.dirname(parent)
        if row[0]=="link":
            target=row[1];seen={name}
            while True:
                require(target in entries and target not in seen)
                seen.add(target);value=entries[target]
                if value[0]!="link":
                    require(value[0] in ("file","directory"));break
                target=value[1]
    # The bundled trust store must be an independently hashed regular file
    # (no link to system/local Java CA files).
    required=["bin/java","release","lib/modules","lib/server/libjvm.so","lib/security/cacerts"]
    for name in required:
        require(entries.get(PORTABLE_ROOT+"/"+name,("missing",))[0]=="file")
    report.update(entries=len(entries),expanded_bytes=expanded,
                  inventory_sha256=hashlib.sha256(json.dumps(sorted(entries.items()),separators=(",",":")).encode()).hexdigest(),
                  fixed_file_sha256={name:entries[PORTABLE_ROOT+"/"+name][2] for name in required},
                  external_links=0,archive_self_contained_trust=True)
    return report


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--gradle-archive",type=Path)
    parser.add_argument("--jdk-deb",type=Path)
    parser.add_argument("--jre-deb",type=Path)
    parser.add_argument("--portable-archive",type=Path)
    args=parser.parse_args()
    report=dict(gradle=dict(version=GRADLE_VERSION,url=GRADLE_URL,sha256=GRADLE_SHA,byte_cap=GRADLE_CAP),
                jdk=dict(version=JDK_VERSION,url=DEBIAN_PATH+JDK_NAME,sha256=JDK_SHA,size=JDK_SIZE),
                jre=dict(version=JDK_VERSION,url=DEBIAN_PATH+JRE_NAME,sha256=JRE_SHA,size=JRE_SIZE),
                portable=dict(version=PORTABLE_VERSION,url=PORTABLE_URL,size=PORTABLE_SIZE,sha256=PORTABLE_SHA),
                runtime_executed=False,installed=False,jdk_runtime_provenance_verified=False)
    if args.gradle_archive:
        report["gradle_verified"]=gradle_inventory(args.gradle_archive)
    if args.jdk_deb:
        report["jdk_archive_verified"]=archive_sha(args.jdk_deb,JDK_SHA,JDK_SIZE,JDK_SIZE)
    if args.jre_deb:
        report["jre_archive_verified"]=archive_sha(args.jre_deb,JRE_SHA,JRE_SIZE,JRE_SIZE)
    if args.portable_archive:
        report["portable_archive_verified"]=portable_inventory(args.portable_archive)
    # Archive hashes alone do not prove the installed local JDK runtime.
    print(json.dumps(report,sort_keys=True,indent=2))


if __name__=="__main__":
    main()
