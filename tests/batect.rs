//! Synthetic, inert declaration fragments. No wrapper is executed.
use renovo::providers::batect::{Approval, Release, apply};
use sha2::{Digest, Sha256};

const FILE: &str = "app/batect";
const OLD: &str = include_str!("../fixtures/batect/old-unix.txt");
const NEW: &str = include_str!("../fixtures/batect/new-unix.txt");
const CMD: &str = include_str!("../fixtures/batect/old-windows.txt");
const UPDATED: &str = include_str!("../fixtures/batect/new-windows.txt");
const JAR: &[u8] = b"new synthetic payload";

fn hash(data: &[u8]) -> [u8; 32] {
    Sha256::digest(data).into()
}

fn crlf(input: &str) -> String {
    input.replace("\r\n", "\n").replace('\n', "\r\n")
}

fn approval() -> Approval<'static> {
    Approval {
        file: FILE,
        current: Release {
            version: "0.84.0",
            jar: hash(b"old synthetic payload"),
            unix: hash(OLD.as_bytes()),
            windows: hash(crlf(CMD).as_bytes()),
        },
        next: Release {
            version: "0.85.0",
            jar: hash(JAR),
            unix: hash(NEW.as_bytes()),
            windows: hash(crlf(UPDATED).as_bytes()),
        },
    }
}

#[test]
fn both_complete_release_assets_and_checksum_must_agree() -> Result<(), String> {
    let review = approval();
    let cmd = crlf(CMD);
    let output = apply(FILE, OLD, &cmd, JAR, &review)?;
    assert_eq!(output.unix, NEW);
    assert_eq!(output.windows, crlf(UPDATED));
    assert!(apply(FILE, &output.unix, &output.windows, JAR, &review).is_err());
    assert!(apply(FILE, OLD, &cmd, b"unapproved", &review).is_err());
    assert!(apply("other/batect", OLD, &cmd, JAR, &review).is_err());
    let mut stale = approval();
    stale.next.windows = hash(b"different release script");
    assert!(apply(FILE, OLD, &cmd, JAR, &stale).is_err());
    Ok(())
}

#[test]
fn unsupported_declarations_and_unsafe_paths_are_held_even_if_reviewed() {
    for path in [
        "../batect",
        "/batect",
        ".git/batect",
        "batect.cmd",
        "a//batect",
    ] {
        let review = Approval {
            file: path,
            ..approval()
        };
        assert!(apply(path, OLD, &crlf(CMD), JAR, &review).is_err());
    }
    for changed in [
        OLD.repeat(2),
        OLD.replace("0.84.0", "0.82.0"),
        OLD.replace("CHECKSUM=", "CHECKSUM_OTHER="),
    ] {
        let mut review = approval();
        review.current.unix = hash(changed.as_bytes());
        review.next.unix = hash(changed.replace("0.84.0", "0.85.0").as_bytes());
        assert!(apply(FILE, &changed, &crlf(CMD), JAR, &review).is_err());
    }
    for bad in ["0.84.0", "0.83.0", "0.86.0-rc.1", "not-a-release"] {
        let mut review = approval();
        review.next.version = bad;
        assert!(apply(FILE, OLD, &crlf(CMD), JAR, &review).is_err());
    }
}
