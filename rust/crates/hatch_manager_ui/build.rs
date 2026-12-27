//! Notes the branch, the commit, and the time of the build, for the title bar, and puts the icon
//! in the program.

use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

const ICON: &str = "../../../installer/assets/HatchManager.ico";

/// What git answers, or nothing where there is no git.
fn git(arguments: &[&str]) -> Option<String> {
    let output = Command::new("git").args(arguments).output().ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    let text = text.trim();
    (output.status.success() && !text.is_empty()).then(|| text.to_owned())
}

fn main() {
    // All that this program is made of, so that the time is the one of the last change.
    let ours = [
        "build.rs",
        "Cargo.toml",
        "src",
        "assets",
        "../hatch_manager_protocol",
        "../../../docs/help",
    ];
    for path in ours {
        println!("cargo:rerun-if-changed={path}");
    }
    // The log gets a line with every commit and every change of branch, but git can work without
    // one. A path that is not there would make every build run this again.
    for name in ["logs/HEAD", "HEAD", "packed-refs", "refs"] {
        if let Some(path) = git(&["rev-parse", "--git-path", name])
            && std::path::Path::new(&path).exists()
        {
            println!("cargo:rerun-if-changed={path}");
        }
    }
    let or_unknown = |answer: Option<String>| answer.unwrap_or_else(|| "unknown".to_owned());
    let branch = match or_unknown(git(&["rev-parse", "--abbrev-ref", "HEAD"])) {
        none if none == "HEAD" => "detached".to_owned(),
        branch => branch,
    };
    let commit = or_unknown(git(&["rev-parse", "--short=7", "HEAD"]));
    // Cargo.lock is not in it: a build in the folder with all the kits changes that by itself.
    let mut status = vec!["status", "--porcelain", "--"];
    status.extend(ours);
    let changes = if git(&status).is_some() {
        "+changes"
    } else {
        ""
    };
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    println!("cargo:rustc-env=HATCH_BRANCH={branch}");
    println!("cargo:rustc-env=HATCH_COMMIT={commit}{changes}");
    println!("cargo:rustc-env=HATCH_BUILT={seconds}");

    // Explorer and Task Manager show it. Without Windows' resource compiler there is none.
    println!("cargo:rerun-if-changed={ICON}");
    let mut resource = winresource::WindowsResource::new();
    resource.set_icon(ICON);
    if let Err(error) = resource.compile() {
        println!("cargo:warning=the program has no icon: {error}");
    }
}
