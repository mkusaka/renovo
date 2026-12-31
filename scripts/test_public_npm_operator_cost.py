"""Unit accounting/scope controls; they do not execute the pinned reference."""
import hashlib
import json
from pathlib import Path
import sys
import unittest

from public_npm_operator_cost import (LOGGER_NOT_INITIALIZED, child, native_extract, native_plan, normalized, stderr_class,
    prepare_case, probe_source, reference_report, summarize)
from public_npm_oracle import PROBE, MANIFEST, LOCK
from compare import load


class PublicNpmOperatorCost(unittest.TestCase):
    def setUp(self):
        self.files = {MANIFEST:'{"dependencies":{"first":"^1.0.0"},"devDependencies":{"other":"^2.0.0"}}',
                      LOCK:'{"lockfileVersion":3,"packages":{"node_modules/first":{"version":"1.1.0"},"node_modules/other":{"version":"2.1.0"}}}'}
        self.case=prepare_case(self.files,"bump",False)
        _,self.rows,self.declarations,_,_,_,self.key=self.case
        self.sha=hashlib.sha256(self.files[MANIFEST].encode()).hexdigest()

    def test_only_exact_pinned_upstream_logger_notice_is_allowed(self):
        self.assertEqual(stderr_class(b"", False), "empty")
        self.assertEqual(stderr_class(b"", True), "empty")
        self.assertEqual(stderr_class(LOGGER_NOT_INITIALIZED, True), "pinned_uninitialized_logger_notice")
        for invalid, upstream in [(LOGGER_NOT_INITIALIZED, False), (LOGGER_NOT_INITIALIZED+b"review failure",True), (b"some warning",True)]:
            with self.assertRaises(ValueError): stderr_class(invalid,upstream)

    def test_probe_changes_only_two_existing_mode_loops(self):
        for mode in ("auto","bump"):
            for locked in (True,False):
                source=probe_source(mode,locked)
                restored=source.replace(f'for(const mode of ["{mode}"]){{',"for(const mode of ['auto','bump']){").replace(
                    f"for(const floor of [{'false' if locked else 'true'}]){{","for(const floor of [false,true]){")
                self.assertEqual(restored,PROBE)

    def test_prepared_inputs_are_manifest_identity_and_matching_catalogs(self):
        info,_,_,source,upstream,native,key=self.case
        self.assertEqual(json.loads(upstream),[self.files])
        snapshot=load(native)
        self.assertEqual(snapshot["files"],self.files)
        self.assertEqual(snapshot["releases"],{"npm:first":["1.0.0","1.1.0"],"npm:other":["2.0.0","2.1.0"]})
        self.assertEqual(info["declarations"],2)
        self.assertEqual(key,"bump_both")
        self.assertEqual(info["source_probe_sha256"],hashlib.sha256(source.encode()).hexdigest())
        self.assertEqual(load(prepare_case(self.files,"auto",True)[5])["releases"],{"npm:first":["1.1.0"],"npm:other":["2.1.0"]})

    def test_exact_reference_and_normalized_changes(self):
        report={"inputs":self.declarations,self.key:{"changes":[["other","^2.1.0"]],"digest":self.sha}}
        self.assertEqual(reference_report(json.dumps([report]).encode(),self.rows,self.declarations,self.key),
                         normalized(self.rows,[["other","^2.1.0"]],self.sha))
        for bad in ([],[["other","^2.1.0"],["other","^2.1.0"]],[["foreign","^2.1.0"]]):
            if not bad:
                self.assertEqual(normalized(self.rows,bad,self.sha)["changes"],[])
            else:
                with self.assertRaises(ValueError): normalized(self.rows,bad,self.sha)
        with self.assertRaises(ValueError):
            reference_report(json.dumps([dict(report,extra=True)]).encode(),self.rows,self.declarations,self.key)

    def test_native_extract_and_plan_require_completed_scope(self):
        def extracted(name,row): return dict(manager="npm",datasource="npm",file=MANIFEST,name=name,current=row[2])
        deps=[extracted(name,row) for name,row in self.rows.items()]
        native_extract(json.dumps(deps).encode(),self.rows)
        with self.assertRaises(ValueError): native_extract(json.dumps(deps[:1]).encode(),self.rows)
        plan={"warnings":[],"groups":[{"name":"combined","jobs":[{"manager":"npm","updates":[{"dep":{"name":"first"},"next":"^1.1.0"}]}]}]}
        self.assertEqual(native_plan(json.dumps(plan).encode()),[["first","^1.1.0"]])
        self.assertEqual(native_plan(b'{"warnings":[],"groups":[]}'),[])
        plan["warnings"]=["unreviewed"]
        with self.assertRaises(ValueError): native_plan(json.dumps(plan).encode())

    @unittest.skipUnless(sys.platform=="linux" and Path("/proc/self/smaps_rollup").exists(),"Linux child accounting")
    def test_sequential_child_exact_capture_and_usage(self):
        command=[sys.executable,"-I","-S","-c","import sys,time; data=sys.stdin.buffer.read(); time.sleep(.02); sys.stdout.buffer.write(data)"]
        data,metrics=child(command,None,{},b"sample",True)
        self.assertEqual(data,b"sample")
        self.assertGreater(metrics["peak_rss_kib"],0)
        self.assertGreater(metrics["wall_ns"],0)
        row=dict(wall_ns=metrics["wall_ns"],child_count=1,children=[metrics],user_seconds=metrics["user_seconds"],
                 system_seconds=metrics["system_seconds"],largest_child_peak_rss_kib=metrics["peak_rss_kib"])
        summary=summarize([row,row],True)
        self.assertEqual(summary["tasks"],2)
        self.assertEqual(summary["largest_child_peak_rss_kib"],metrics["peak_rss_kib"])
        self.assertEqual(summary["memory"]["sampled_children"],2)
        with self.assertRaises(ValueError): child([sys.executable,"-I","-S","-c","import sys; print('bad',file=sys.stderr)"],None,{},b"",False)
        note_command=[sys.executable,"-I","-S","-c",f"import sys;sys.stderr.buffer.write({LOGGER_NOT_INITIALIZED!r});sys.stdout.buffer.write(b'ok')"]
        exact,notice=child(note_command,None,{},b"",False,upstream=True)
        self.assertEqual(exact,b"ok")
        self.assertEqual(notice["stderr_class"],"pinned_uninitialized_logger_notice")
        self.assertEqual(notice["stderr_sha256"],hashlib.sha256(LOGGER_NOT_INITIALIZED).hexdigest())
        with self.assertRaises(ValueError): child(note_command,None,{},b"",False)



if __name__=="__main__": unittest.main()
