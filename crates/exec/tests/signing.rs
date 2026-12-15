use std::{error::Error, fmt::Write, fs, iter, num::NonZeroUsize, path::Path};

use pgp::composed::{ArmorOptions, Deserializable, DetachedSignature, KeyType, SecretKeyParamsBuilder};
use raddle_exec::{Options, execute};
use raddle_model::{StartParameter, load};
use raddle_plan::plan;
use raddle_testing::{assert_fixture_snapshot, indoc, quietly, unpack};
use walkdir::WalkDir;

const OPTIONS: Options = Options {
    workers: NonZeroUsize::MIN,
    keep_going: false,
    rerun: false,
    build_cache: None,
    daemon: false,
};

const SIGNED: &str = indoc! {r#"
    --- settings.toml
    name = "demo"
    --- gradle.properties
    group=org.example
    version=1.0
    --- build.toml
    plugins = ["java", "maven-publish", "signing"]
    [publishing]
    repositories = [{ maven = { name = "internal", url = "build/repo" } }]
    [publishing.publications.maven]
    from = "java"
    [signing]
    sign = ["maven"]
    --- src/main/resources/demo.properties
    name=demo
"#};

fn published(dir: &Path, properties: Vec<(String, String)>) -> String {
    let start = StartParameter::new(None, [], Vec::new(), properties);
    let (build, current) = load(dir, start).expect("build loads");
    let plan = plan(&build, current, &["publish"], &[] as &[&str]).expect("plan builds");
    let summary =
        quietly(|output| execute(&build, &plan, OPTIONS, output, &mut |_, _| {})).expect("history is writable");
    let failures = summary.into_failures().iter().fold(String::new(), |mut out, failure| {
        let mut causes = iter::successors(failure.source(), |&cause| cause.source());
        write!(out, "{failure}")
            .and_then(|()| causes.try_for_each(|cause| write!(out, "\n> {cause}")))
            .unwrap_or(());
        out
    });
    let repository = dir.join("build/repo");
    let files = WalkDir::new(&repository)
        .sort_by_file_name()
        .into_iter()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_file())
        .map(|entry| {
            let relative = entry.path().strip_prefix(&repository).unwrap_or_else(|_| entry.path());
            relative.to_string_lossy().replace('\\', "/")
        })
        .filter(|name| !name.contains("maven-metadata"))
        .collect::<Vec<_>>();
    format!("{failures}\n{}\n", files.join("\n"))
}

#[test]
fn publications_are_signed_like_gradle() {
    let params = SecretKeyParamsBuilder::default()
        .key_type(KeyType::Ed25519Legacy)
        .can_certify(true)
        .can_sign(true)
        .primary_user_id("Raddle <raddle@example.org>".into())
        .build()
        .expect("key parameters build");
    let key = params.generate(rand::thread_rng()).expect("key generates");
    let armored = key.to_armored_string(ArmorOptions::default()).expect("key armors");
    let public = key.to_public_key();
    let dir = unpack(SIGNED).expect("fixture unpacks");
    let keyed = vec![
        ("signingKey".to_owned(), armored),
        ("signingPassword".to_owned(), String::new()),
    ];
    let signed = published(dir.path(), keyed);
    let repository = dir.path().join("build/repo");
    let verified = WalkDir::new(&repository)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|entry| entry.path().extension().is_some_and(|extension| extension == "asc"))
        .all(|entry| {
            let content = fs::read(entry.path().with_extension("")).expect("signed file reads");
            let text = fs::read_to_string(entry.path()).expect("signature reads");
            let (signature, _) = DetachedSignature::from_armor_single(text.as_bytes()).expect("signature parses");
            signature.verify(&public, &content).is_ok()
        });
    let unsigned = unpack(SIGNED).expect("fixture unpacks");
    let missing = published(unsigned.path(), Vec::new());
    let optional =
        unpack(&SIGNED.replace("sign = [\"maven\"]", "sign = [\"maven\"]\nrequired = false")).expect("fixture unpacks");
    let skipped = published(optional.path(), Vec::new());
    let wrong = published(
        unpack(SIGNED).expect("fixture unpacks").path(),
        vec![
            ("signing.keyId".to_owned(), "0xABC".to_owned()),
            ("signing.password".to_owned(), String::new()),
            ("signing.secretKeyRingFile".to_owned(), "missing.gpg".to_owned()),
        ],
    );
    assert!(verified, "every signature verifies against the signing key");
    assert_fixture_snapshot!(
        SIGNED,
        format!("signed:{signed}\nwithout a signatory:{missing}\nnot required:{skipped}\nbad key id:{wrong}")
    );
}
