//! Tests of `webdiff::site::snapshot` (f0013) against the fixture sites
//! `site-a` and `site-b`.
#![cfg(all(feature = "crawl", feature = "seo"))]

use std::collections::BTreeMap;
use std::path::Path;

use webdiff::site::snapshot::Snapshot;
use webdiff::site::{Check, FailClass, Options, Site};
use webdiff::url::Url;
use webdiff_fixture_server::FixtureServer;

/// The site at the root of `server`.
fn site(server: &FixtureServer) -> Site {
    Site::new(Url::parse(&server.url_for("/")).unwrap())
}

/// The options of the comparison of `site-a` with `site-b`.
fn options() -> Options {
    Options {
        rules: vec!["/de/produkte/=/de/products/".parse().unwrap()],
        fail_on: vec![FailClass::Missing],
        ..Options::default()
    }
}

/// Each file of the directory `dir`, by its path in it, with its text.
fn files(dir: &Path) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(path) = stack.pop() {
        for entry in std::fs::read_dir(&path).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let name = path.strip_prefix(dir).unwrap().display().to_string();
                found.insert(name, std::fs::read_to_string(&path).unwrap());
            }
        }
    }
    found
}

#[tokio::test]
async fn a_snapshot_of_the_old_site_gives_the_report_of_the_live_site() {
    let old = FixtureServer::start("site-a").expect("start site-a");
    let new = FixtureServer::start("site-b").expect("start site-b");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("old");

    let live = Check::new(site(&old), site(&new), options())
        .run()
        .await
        .expect("compare the live sites");
    Snapshot::take(site(&old))
        .run()
        .await
        .expect("take the snapshot")
        .write(&path)
        .expect("write the snapshot");
    let snapshot = Snapshot::read(&path).expect("read the snapshot");
    assert_eq!(snapshot.start().as_str(), old.url_for("/"));
    let saved = Check::new(snapshot.site(), site(&new), options())
        .with_old_snapshot(snapshot)
        .run()
        .await
        .expect("compare the snapshot with the live site");

    let json = |report: &webdiff::site::Report| -> serde_json::Value {
        serde_json::from_str(&report.to_json()).unwrap()
    };
    assert_eq!(json(&saved), json(&live));
    assert_eq!(saved.text(), live.text());
}

#[tokio::test]
async fn two_snapshots_of_the_same_site_are_the_same_but_for_the_time() {
    let server = FixtureServer::start("site-b").expect("start site-b");
    let dir = tempfile::tempdir().unwrap();
    let (first, second) = (dir.path().join("first"), dir.path().join("second"));

    for path in [&first, &second] {
        Snapshot::take(site(&server))
            .run()
            .await
            .expect("take the snapshot")
            .write(path)
            .expect("write the snapshot");
    }

    let without_time = |files: BTreeMap<String, String>| -> BTreeMap<String, String> {
        files
            .into_iter()
            .map(|(name, text)| {
                let text = text
                    .lines()
                    .filter(|line| !line.trim_start().starts_with("\"created\""))
                    .collect::<Vec<_>>()
                    .join("\n");
                (name, text)
            })
            .collect()
    };
    let (first, second) = (files(&first), files(&second));
    assert!(first.contains_key("manifest.json"));
    assert!(first.contains_key("robots.txt"));
    assert!(first.contains_key("sitemap.json"));
    assert!(
        first
            .keys()
            .filter(|name| name.starts_with("pages"))
            .count()
            > 5
    );
    assert_eq!(without_time(first), without_time(second));
}

#[tokio::test]
async fn a_snapshot_of_the_new_site_sends_no_request_of_the_link_check() {
    let old = FixtureServer::start("site-a").expect("start site-a");
    let new = FixtureServer::start("site-b").expect("start site-b");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("new");
    Snapshot::take(site(&new))
        .run()
        .await
        .unwrap()
        .write(&path)
        .unwrap();
    let requests = new.requests().len();

    let snapshot = Snapshot::read(&path).unwrap();
    let report = Check::new(site(&old), snapshot.site(), options())
        .with_new_snapshot(snapshot)
        .run()
        .await
        .expect("compare the live site with the snapshot");

    // The comparison reads no page of the new site again, and the link
    // check sends no HEAD request: the assets have no status.
    assert_eq!(new.requests().len(), requests);
    assert_eq!(report.links().requested, 0);
    assert!(report.links().unchecked > 0);
    assert_eq!(report.comparison().matched.len(), 7);
}

#[test]
fn a_directory_with_other_files_and_an_other_schema_are_errors() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("notes.txt"), "mine").unwrap();
    let error = Snapshot::read(dir.path()).unwrap_err();
    assert!(error.to_string().contains("manifest.json"), "{error}");

    std::fs::write(
        dir.path().join("manifest.json"),
        r#"{"schema_version": 99, "tool": {"name": "webdiff", "version": "9.9.9"}}"#,
    )
    .unwrap();
    let error = Snapshot::read(dir.path()).unwrap_err();
    assert!(error.to_string().contains("schema version 99"), "{error}");
}

#[cfg(unix)]
#[tokio::test]
async fn a_symbolic_link_in_a_snapshot_is_never_followed() {
    use std::os::unix::fs::symlink;
    let server = FixtureServer::start("site-b").expect("start site-b");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("snap");
    let snapshot = Snapshot::take(site(&server)).run().await.unwrap();
    snapshot.write(&path).unwrap();

    // An old snapshot from an other person: robots.txt is a link to a file
    // outside the snapshot, which does not exist yet.
    let outside = dir.path().join("outside.txt");
    std::fs::remove_file(path.join("robots.txt")).unwrap();
    symlink(&outside, path.join("robots.txt")).unwrap();
    let error = snapshot.write(&path).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("robots.txt is not a regular file"),
        "{error}"
    );
    assert!(!outside.exists());

    // A read does not follow a link either.
    let other = dir.path().join("other");
    snapshot.write(&other).unwrap();
    let manifest = dir.path().join("manifest-copy.json");
    std::fs::rename(other.join("manifest.json"), &manifest).unwrap();
    symlink(&manifest, other.join("manifest.json")).unwrap();
    let error = Snapshot::read(&other).unwrap_err();
    assert!(
        error.to_string().contains("is not a regular file"),
        "{error}"
    );

    // A link in place of `pages` is an error of the read too.
    let third = dir.path().join("third");
    snapshot.write(&third).unwrap();
    std::fs::rename(third.join("pages"), dir.path().join("pages-elsewhere")).unwrap();
    symlink(dir.path().join("pages-elsewhere"), third.join("pages")).unwrap();
    let error = Snapshot::read(&third).unwrap_err();
    assert!(
        error.to_string().contains("pages is not a directory"),
        "{error}"
    );
}

#[tokio::test]
async fn a_snapshot_replaces_only_a_snapshot_of_webdiff() {
    let server = FixtureServer::start("site-a").expect("start site-a");
    let dir = tempfile::tempdir().unwrap();
    let snapshot = Snapshot::take(site(&server)).run().await.unwrap();

    // The public directory of a web app has its own manifest.json and
    // robots.txt. A snapshot must not replace it.
    let public = dir.path().join("public");
    std::fs::create_dir_all(&public).unwrap();
    std::fs::write(
        public.join("manifest.json"),
        r#"{"name": "app", "tool": {"name": "app"}}"#,
    )
    .unwrap();
    std::fs::write(public.join("robots.txt"), "User-agent: *\n").unwrap();
    let error = Snapshot::check_output(&public).unwrap_err();
    assert!(error.to_string().contains("not a snapshot"), "{error}");
    assert!(snapshot.write(&public).is_err());
    assert_eq!(
        std::fs::read_to_string(public.join("robots.txt")).unwrap(),
        "User-agent: *\n"
    );
    // A snapshot with a file of the user in it is not replaced either.
    let mine = dir.path().join("mine");
    snapshot.write(&mine).unwrap();
    std::fs::write(mine.join("notes.txt"), "mine").unwrap();
    assert!(Snapshot::check_output(&mine).is_err());

    // A snapshot replaces a snapshot, and leaves no other directory.
    let snap = dir.path().join("snap");
    snapshot.write(&snap).unwrap();
    snapshot.write(&snap).unwrap();
    let mut names: Vec<String> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["mine", "public", "snap"]);
    assert_eq!(Snapshot::read(&snap).unwrap().pages(), snapshot.pages());
}

#[tokio::test]
async fn a_snapshot_needs_an_http_url() {
    let site = Site::new(Url::parse("staging.example:8080/").unwrap());
    let error = Snapshot::take(site).run().await.unwrap_err();
    assert!(matches!(error, webdiff::Error::NotHttp { .. }), "{error}");
}
