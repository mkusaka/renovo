//! Launch a test subject with only the three intended standard streams.
//! Runner pipes are not controller grants. Deliberate inheritance tests
//! use a separate launcher with an explicit descriptor allow-list.
use std::process::Command;

pub fn command() -> Command {
    #[cfg(target_os = "linux")]
    {
        let mut cmd = Command::new("/usr/bin/python3");
        cmd.env_clear()
            .args([
                "-I",
                "-S",
                "-c",
                r#"
import os, sys
os.closerange(3, 2147483647)
os.environ.pop("LC_CTYPE", None)
os.execv(sys.argv[1], sys.argv[1:])
"#,
            ])
            .arg(env!("CARGO_BIN_EXE_renovo"));
        cmd
    }
    #[cfg(not(target_os = "linux"))]
    Command::new(env!("CARGO_BIN_EXE_renovo"))
}
