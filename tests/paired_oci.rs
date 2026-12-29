//! Run the trusted CLI, two channel children and a test transport in one
//! disposable network namespace. See docs/security.md for the image build.
#![cfg(target_os = "linux")]
#![forbid(unsafe_code)]

#[test]
#[ignore = "requires rootless Podman and the test-only RENOVO_PAIRED_IMAGE"]
fn private_metadata_pair_in_egress_denied_container() {
    use renovo::sandbox::{Limits, run_offline};
    let image = std::env::var("RENOVO_PAIRED_IMAGE")
        .unwrap_or_else(|_| panic!("missing paired probe image"));
    assert_eq!(
        run_offline(
            &image,
            &["/probe"],
            Limits {
                memory_mib: 256,
                timeout_secs: 60,
            },
        ),
        Ok(()),
        "offline paired process probe failed"
    );
}
