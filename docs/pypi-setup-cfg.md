# Fixed ordinary setup.cfg exact Python dependencies

Pinned Renovate source comparison used the existing archived NumPy and
azure-cli-monitor project bodies and root setup.cfg containing only
the options install_requires block. Five single and five pair cases,
15 exact owners, 30 mocked current/fresh lookups and 8 edited manifests
(11 ordered literal edits) passed. No Python code, lock, installer,
project execution, transport or worker ran. Source fixture SHA256
0880fe1b4fa4488718a08d0334b705be5c236d8026669c07c6824ed7183fe7e4.
Native reproduction separately completed below.

Fresh assembled native production tree
181f1214d76f97eb7a07476696817cae629314931170e36aec1c05cadbb514b8
passed 61 ordinary targeted Rust cases (including ten PyPI cases and
the new setup.cfg source lifecycle), 18 Go MVS cases, fmt and strict
all-target/all-feature Clippy (2m29), docs. Initial capabilities command
had an invalid option; existing no-argument check then passed unchanged.
Release built in 9m38, independently gzip-restored to identical bytes:
binary c0b98e8bc86c74f138bf9c35877060f65e7c4fea65b693efe75ee6df217a6aa9,
gzip 17e2df3a57530256be670d0f88c2d52447bc4bc2095aa2537a823a81e0e54ee4.
The independent ordinary native comparator passed 34 compact, 34 full,
60 old labels and six inventory commands. Exact raw SHA 0198fae38b1d81f29b00fb8838ccd8e220f76f3d743395ad2c0845a5d57df598.
Scope is a single root setup.cfg literal install_requires block, one
or two exact direct pins, no other sections, lock, installation or runtime.
The full assembled 161-stage ordinary replay subsequently passed; see the progress checkpoint and raw evidence.
