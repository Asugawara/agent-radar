use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for e in fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let dest = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &dest);
        } else {
            fs::copy(e.path(), dest).unwrap();
        }
    }
}

/// A private copy of the `basic` fixture.
fn fixture(name: &str) -> PathBuf {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/basic");
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&dir);
    copy_dir(&src, &dir);
    dir
}

fn radar(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_radar"))
        .arg("--root")
        .arg(root)
        .args(args)
        .output()
        .unwrap()
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn edit(path: &Path, f: impl Fn(&str) -> String) {
    let s = fs::read_to_string(path).unwrap();
    fs::write(path, f(&s)).unwrap();
}

fn write_enrich(path: &Path, stars: u64) {
    let text = format!(
        r#"{{"Owner/Alpha": {{"stars": {stars}, "pushed_at": "2026-11-01T00:00:00Z", "archived": false}}}}"#
    );
    fs::write(path, text).unwrap();
}

fn stars_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn record(dir: &Path, date: &str) -> Output {
    radar(
        dir,
        &[
            "stars",
            "record",
            "--enrich",
            dir.join("enrich.json").to_str().unwrap(),
            "--history",
            dir.join("stars.json").to_str().unwrap(),
            "--date",
            date,
        ],
    )
}

#[test]
fn stars_record_keeps_one_count_per_day() {
    let dir = stars_dir("stars-record");
    write_enrich(&dir.join("enrich.json"), 10);
    let o = record(&dir, "2026-12-01");
    assert!(o.status.success(), "{}", stdout(&o));

    write_enrich(&dir.join("enrich.json"), 12);
    let o = record(&dir, "2026-12-01");
    assert!(o.status.success(), "{}", stdout(&o));

    write_enrich(&dir.join("enrich.json"), 15);
    let o = record(&dir, "2026-12-02");
    assert!(o.status.success(), "{}", stdout(&o));

    let history: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(dir.join("stars.json")).unwrap()).unwrap();
    assert_eq!(
        history,
        serde_json::json!({"owner/alpha": {"2026-12-01": 12, "2026-12-02": 15}})
    );
}

#[test]
fn stars_record_rejects_bad_date() {
    let dir = stars_dir("stars-bad-date");
    write_enrich(&dir.join("enrich.json"), 10);
    let o = record(&dir, "2026-13-01");
    assert!(!o.status.success());
    assert!(
        String::from_utf8_lossy(&o.stderr).contains("invalid --date"),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
}

#[test]
fn valid_fixture_passes() {
    let root = fixture("valid");
    let o = radar(&root, &["validate"]);
    assert!(o.status.success(), "{}", stdout(&o));
    assert!(radar(&root, &["fmt", "--check"]).status.success());
}

#[test]
fn unknown_tag_fails_with_suggestion() {
    let root = fixture("unknown-tag");
    edit(&root.join("data/tools/beta.toml"), |s| {
        s.replace("\"cli\"", "\"clii\"")
    });
    let o = radar(&root, &["validate"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(
        stdout(&o).contains("data/tools/beta.toml: unknown tag \"clii\" (did you mean \"cli\"?)"),
        "{}",
        stdout(&o)
    );
}

#[test]
fn category_count_is_enforced() {
    let root = fixture("category-count");
    let beta = root.join("data/tools/beta.toml");
    edit(&beta, |s| s.replace("\"memory\", \"gateway\", ", ""));
    let o = radar(&root, &["validate"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(
        stdout(&o).contains("facet \"category\" needs at least 1 tag(s), found 0"),
        "{}",
        stdout(&o)
    );

    edit(&beta, |s| {
        s.replace(
            "tags = [",
            "tags = [\"coding-agent\", \"sandbox\", \"memory\", \"gateway\", ",
        )
    });
    let o = radar(&root, &["validate"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(
        stdout(&o).contains("facet \"category\" allows at most 3 tag(s), found 4"),
        "{}",
        stdout(&o)
    );
}

#[test]
fn missing_summary_ja_fails() {
    let root = fixture("summary-ja");
    edit(&root.join("data/tools/alpha.toml"), |s| {
        s.replace("summary.ja = \"Alpha の日本語説明\"\n", "")
    });
    let o = radar(&root, &["validate"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(
        stdout(&o).contains("summary.ja is missing"),
        "{}",
        stdout(&o)
    );
}

#[test]
fn i18n_mismatch_fails() {
    let root = fixture("i18n");
    edit(&root.join("i18n/ja.toml"), |s| {
        s.replace("home = \"ホーム\"\n", "")
    });
    let o = radar(&root, &["validate"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(
        stdout(&o).contains("i18n/ja.toml: key \"header.home\" is missing"),
        "{}",
        stdout(&o)
    );
}

#[test]
fn fmt_check_then_fmt() {
    let root = fixture("fmt");
    let alpha = root.join("data/tools/alpha.toml");
    edit(&alpha, |s| {
        format!(
            "# keep me\n{}",
            s.replace("name = \"Alpha\"\n", "")
                .replace("tags =", "name = \"Alpha\"\ntags =")
        )
    });
    let o = radar(&root, &["fmt", "--check"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(stdout(&o).contains("data/tools/alpha.toml"));
    assert!(radar(&root, &["fmt"]).status.success());
    assert!(radar(&root, &["fmt", "--check"]).status.success());
    let text = fs::read_to_string(&alpha).unwrap();
    assert!(text.contains("# keep me"));
    assert!(text.find("name =").unwrap() < text.find("url =").unwrap());
}

#[test]
fn tags_rename_and_merge() {
    let root = fixture("tags");
    let o = radar(&root, &["tags", "rename", "parallel", "concurrent"]);
    assert!(o.status.success(), "{:?}", o);
    assert!(
        fs::read_to_string(root.join("data/tools/alpha.toml"))
            .unwrap()
            .contains("\"concurrent\"")
    );
    assert!(
        fs::read_to_string(root.join("data/tags.toml"))
            .unwrap()
            .contains("aliases = [\"parallel\"]")
    );
    assert!(radar(&root, &["validate"]).status.success());
    assert!(radar(&root, &["fmt", "--check"]).status.success());

    let o = radar(&root, &["tags", "merge", "gateway", "memory"]);
    assert!(o.status.success(), "{:?}", o);
    let beta = fs::read_to_string(root.join("data/tools/beta.toml")).unwrap();
    assert_eq!(beta.matches("\"memory\"").count(), 1);
    assert!(!beta.contains("gateway"));
    assert!(radar(&root, &["validate"]).status.success());
    // Using the old name now points at the new one.
    edit(&root.join("data/tools/beta.toml"), |s| {
        s.replace("\"memory\"", "\"gateway\"")
    });
    let o = radar(&root, &["validate"]);
    assert!(
        stdout(&o).contains("tag \"gateway\" is an alias; use \"memory\""),
        "{}",
        stdout(&o)
    );
}

#[test]
fn build_renders_both_languages() {
    let root = fixture("build");
    let out = root.join("out");
    let o = radar(
        &root,
        &["build", "--base-url", "/x/", "--out", out.to_str().unwrap()],
    );
    assert!(o.status.success(), "{:?}", o);
    for p in [
        "index.html",
        "ja/index.html",
        "ja/removed/index.html",
        "tools.json",
        "static/style.css",
        "static/brand/favicon-32.png",
        "static/brand/apple-touch-icon.png",
        "static/brand/logo-48.png",
    ] {
        assert!(out.join(p).exists(), "missing {p}");
    }
    let en = fs::read_to_string(out.join("index.html")).unwrap();
    let ja = fs::read_to_string(out.join("ja/index.html")).unwrap();
    assert!(en.contains("href=\"/x/static/brand/favicon-32.png\""));
    assert!(en.contains("src=\"/x/static/brand/logo-48.png\""));
    assert_eq!(en.matches("<tr").count(), 3);
    assert!(
        en.contains("<div id=\"filters\">")
            && en.contains("id=\"site-data\"")
            && !en.contains("class=\"toolbar\"")
            && en.contains("class=\"badge badge-category\"")
            && en.contains("<span class=\"ic\"><svg class=\"icon\"")
    );
    assert!(
        en.contains("hreflang=\"ja\" href=\"https://asugawara.github.io/x/ja/\"")
            && ja.contains("hreflang=\"en\" href=\"https://asugawara.github.io/x/\"")
            && en.contains("rel=\"canonical\" href=\"https://asugawara.github.io/x/\"")
            && ja.contains("rel=\"canonical\" href=\"https://asugawara.github.io/x/ja/\"")
    );
    assert!(ja.contains("Alpha の日本語説明") && ja.contains("コーディングエージェント"));
    assert!(
        en.contains(">—<"),
        "stars should be a dash without enrich data"
    );
    for (html, base) in [(&en, "/x/ja/"), (&ja, "/x/")] {
        assert!(html.contains(&format!("data-base=\"{base}\"")));
        assert!(html.contains("a.href = a.dataset.base + location.search + location.hash;"));
        assert!(html.contains("localStorage.setItem('lang', a.hreflang)"));
    }
    // No third-party scripts; the table's own links stay on the list (`?tag=`), and the
    // tag pages are linked only from the "Browse by" lists below the table.
    assert!(!en.contains("googletagmanager"));
    assert!(!en.contains("script src=\"https://") && !en.contains("/tools/"));
    let table = &en[en.find("<div id=\"tool-table\"").unwrap()..en.find("</table>").unwrap()];
    assert!(!table.contains("/tags/"), "{table}");
    let browse = &en[en.find("</table>").unwrap()..];
    assert!(
        browse.contains("Browse by category") && browse.contains("href=\"/x/tags/coding-agent/\""),
        "{browse}"
    );
    assert!(
        !browse.contains("Browse by agent"),
        "no works-with facet in the fixture"
    );
    // Name -> official site; category badge -> filter link in the page language.
    assert!(en.contains("<a class=\"tool-name\" href=\"https://alpha.example\" target=\"_blank\" rel=\"noopener\">Alpha</a>"), "{en}");
    assert!(
        en.contains("class=\"badge badge-category\" href=\"/x/?tag=coding-agent\""),
        "{en}"
    );
    assert!(
        ja.contains("class=\"badge badge-category\" href=\"/x/ja/?tag=coding-agent\""),
        "{ja}"
    );
    for f in ["index.html", "ja/index.html"] {
        assert!(
            !fs::read_to_string(out.join(f)).unwrap().contains("[["),
            "{f} has a missing i18n key"
        );
    }
}

#[test]
fn build_embeds_gtm_when_configured() {
    let root = fixture("gtm");
    edit(&root.join("site.toml"), |s| {
        format!("{s}gtm_id = \"GTM-TEST123\"\n")
    });
    let out = root.join("out");
    let o = radar(
        &root,
        &["build", "--base-url", "/x/", "--out", out.to_str().unwrap()],
    );
    assert!(o.status.success(), "{:?}", o);
    for p in ["index.html", "ja/index.html"] {
        let html = fs::read_to_string(out.join(p)).unwrap();
        assert!(html.contains("gtm.js?id=GTM-TEST123"), "{p}");
        assert!(html.contains("gtag('js', new Date())"), "{p}");
        assert!(
            html.contains("location.origin === \"https://asugawara.github.io\""),
            "{p}"
        );
        assert!(html.contains("!window.radarLangRedirect"), "{p}");
    }
}

#[test]
fn build_redirects_saved_language_before_gtm() {
    let root = fixture("lang-redirect");
    edit(&root.join("site.toml"), |s| {
        format!("{s}gtm_id = \"GTM-TEST123\"\n")
    });
    let out = root.join("out");
    let o = radar(
        &root,
        &["build", "--base-url", "/x/", "--out", out.to_str().unwrap()],
    );
    assert!(o.status.success(), "{:?}", o);
    let cases = [
        ("index.html", "\"/x/ja/\"", "ja"),
        ("ja/index.html", "\"/x/\"", "en"),
    ];
    for (p, target, lang) in cases {
        let html = fs::read_to_string(out.join(p)).unwrap();
        let check = html
            .find(&format!("l === \"{lang}\""))
            .unwrap_or_else(|| panic!("{p}: no saved-language check"));
        assert!(html.contains("localStorage.getItem('lang')"), "{p}");
        assert!(
            html.contains(target),
            "{p}: missing redirect target {target}"
        );
        let gtm = html.find("gtm.js?id=").expect("gtm script");
        assert!(check < gtm, "{p}: redirect must come before GTM");
    }
}

#[test]
fn build_rejects_malformed_gtm_id() {
    let root = fixture("gtm-bad");
    edit(&root.join("site.toml"), |s| {
        format!("{s}gtm_id = \"GTM-1'</script>\"\n")
    });
    let out = root.join("out");
    let o = radar(
        &root,
        &["build", "--base-url", "/x/", "--out", out.to_str().unwrap()],
    );
    assert!(!o.status.success());
    assert!(
        String::from_utf8_lossy(&o.stderr).contains("gtm_id"),
        "{:?}",
        o
    );
}

#[test]
fn build_embeds_table_ui_and_copies_wasm_when_present() {
    let root = fixture("wasm");
    let out = root.join("out");
    let build = |root: &Path| {
        let o = radar(
            root,
            &["build", "--base-url", "/x/", "--out", out.to_str().unwrap()],
        );
        assert!(o.status.success(), "{:?}", o);
    };
    build(&root);
    let en = fs::read_to_string(out.join("index.html")).unwrap();
    assert!(en.contains("id=\"ui-strings\"") && en.contains("data-base=\"/x/\""));
    assert!(en.contains("{shown} / {total}"));
    assert!(!en.contains("type=\"module\"") && !out.join("pkg").exists());
    let ja = fs::read_to_string(out.join("ja/index.html")).unwrap();
    assert!(ja.contains("data-base=\"/x/ja/\"") && ja.contains("絞り込み"));

    let pkg = root.join("crates/radar-web/pkg");
    fs::create_dir_all(&pkg).unwrap();
    fs::write(pkg.join("radar_web.js"), "export default function(){}").unwrap();
    fs::write(pkg.join("radar_web_bg.wasm"), "\0asm").unwrap();
    build(&root);
    let en = fs::read_to_string(out.join("index.html")).unwrap();
    assert!(en.contains("<script type=\"module\">import init from \"/x/pkg/radar_web.js\""));
    assert!(out.join("pkg/radar_web_bg.wasm").exists());
    assert!(
        en.contains("class=\"toolbar\"")
            && en.contains("aria-expanded=\"false\"")
            && en.contains("<span class=\"result-count\">2 / 2</span>")
    );
}

#[test]
fn build_with_enrich_and_hidden() {
    let root = fixture("enrich");
    edit(&root.join("data/tools/beta.toml"), |s| {
        format!(
            "{s}repo = \"o/beta\"\nstatus = \"hidden\"\nhidden_reason = \"url: 404\"\nhidden_since = 2026-11-05\n"
        )
    });
    edit(&root.join("data/tools/alpha.toml"), |s| {
        format!("{s}repo = \"o/alpha\"\n")
    });
    fs::write(
        root.join("enrich.json"),
        r#"{"o/alpha": {"stars": 1234, "pushed_at": "2026-11-01T00:00:00Z", "archived": false, "license": "MIT"}}"#,
    )
    .unwrap();
    let out = root.join("out");
    let o = radar(
        &root,
        &[
            "build",
            "--out",
            out.to_str().unwrap(),
            "--enrich",
            root.join("enrich.json").to_str().unwrap(),
        ],
    );
    assert!(
        o.status.success(),
        "{} {}",
        stdout(&o),
        String::from_utf8_lossy(&o.stderr)
    );
    let en = fs::read_to_string(out.join("index.html")).unwrap();
    assert!(en.contains("1.2k</td>") && en.contains("title=\"1234\"") && !en.contains("Beta"));
    assert!(en.contains("title=\"2026-11-01\">") && en.contains(" ago</td>"));
    // alpha has a repository: a small GitHub link next to the name.
    assert!(
        en.contains("class=\"repo-link\" href=\"https://github.com/o/alpha\" target=\"_blank\" rel=\"noopener\" title=\"GitHub\" aria-label=\"GitHub\""),
        "{en}"
    );
    let removed = fs::read_to_string(out.join("removed/index.html")).unwrap();
    assert!(
        removed.contains("Beta") && removed.contains("url: 404") && removed.contains("2026-11-05")
    );
    let json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(out.join("tools.json")).unwrap()).unwrap();
    assert_eq!(json["tools"][0]["stars"], 1234);
    assert_eq!(json["tools"].as_array().unwrap().len(), 1);
}

#[test]
fn build_marks_outdated_tools() {
    // Dates are fixed (2020 and 2099), so the result does not depend on the day of the run.
    let root = fixture("outdated");
    edit(&root.join("data/tools/alpha.toml"), |s| {
        format!("{s}repo = \"o/alpha\"\n")
    });
    edit(&root.join("data/tools/beta.toml"), |s| {
        format!("{s}repo = \"o/beta\"\n")
    });
    fs::write(
        root.join("enrich.json"),
        r#"{"o/alpha": {"stars": 10, "pushed_at": "2020-01-01T00:00:00Z", "archived": false, "license": "MIT"}, "o/beta": {"stars": 20, "pushed_at": "2099-01-01T00:00:00Z", "archived": false, "license": "MIT"}}"#,
    )
    .unwrap();
    let out = root.join("out");
    let o = radar(
        &root,
        &[
            "build",
            "--out",
            out.to_str().unwrap(),
            "--enrich",
            root.join("enrich.json").to_str().unwrap(),
        ],
    );
    assert!(
        o.status.success(),
        "{} {}",
        stdout(&o),
        String::from_utf8_lossy(&o.stderr)
    );
    for (list, tool_page) in [
        ("index.html", "tools/alpha/index.html"),
        ("ja/index.html", "ja/tools/alpha/index.html"),
    ] {
        let html = fs::read_to_string(out.join(list)).unwrap();
        assert_eq!(
            html.matches("badge badge-warn badge-outdated").count(),
            1,
            "{list}"
        );
        let row = |id: &str| {
            html.split(&format!("<tr data-id=\"{id}\">"))
                .nth(1)
                .unwrap()
                .split("</tr>")
                .next()
                .unwrap()
                .to_string()
        };
        let alpha = row("alpha");
        assert!(
            alpha.contains("badge badge-warn badge-outdated") && alpha.contains("2020-01-01"),
            "{alpha}"
        );
        assert!(!row("beta").contains("badge-outdated"));
        let page = fs::read_to_string(out.join(tool_page)).unwrap();
        assert!(page.contains("<p class=\"outdated-note\">") && page.contains("2020-01-01"));
        let beta_page = tool_page.replace("alpha", "beta");
        assert!(
            !fs::read_to_string(out.join(&beta_page))
                .unwrap()
                .contains("outdated-note")
        );
    }
}

#[test]
fn build_with_star_history_shows_gain_and_rising_box() {
    let root = fixture("stars-view");
    edit(&root.join("data/tools/alpha.toml"), |s| {
        format!("{s}repo = \"o/alpha\"\n")
    });
    fs::write(
        root.join("history.json"),
        r#"{"o/alpha": {"2026-11-23": 100, "2026-11-28": 150, "2026-11-30": 1300}}"#,
    )
    .unwrap();
    let out = root.join("out");
    let o = radar(
        &root,
        &[
            "build",
            "--out",
            out.to_str().unwrap(),
            "--stars-history",
            root.join("history.json").to_str().unwrap(),
        ],
    );
    assert!(o.status.success(), "{}", stdout(&o));
    let json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(out.join("tools.json")).unwrap()).unwrap();
    assert_eq!(json["tools"][0]["stars_gain"], 1200);
    assert_eq!(json["gain_window"]["from"], "2026-11-23");
    assert_eq!(json["gain_window"]["to"], "2026-11-30");
    // beta has no repository: no gain.
    assert!(json["tools"][1].get("stars_gain").is_none());
    let en = fs::read_to_string(out.join("index.html")).unwrap();
    assert!(en.contains("class=\"rising\""), "{en}");
    assert!(
        en.contains("+1,200") && en.contains("Nov 23 → Nov 30"),
        "{en}"
    );
    assert!(en.contains("href=\"/agent-radar/?sort=-gain\"") || en.contains("?sort=-gain"));
    let ja = fs::read_to_string(out.join("ja/index.html")).unwrap();
    assert!(ja.contains("class=\"rising\"") && ja.contains("11/23 → 11/30"));
}

#[test]
fn build_without_star_history_has_no_rising_box() {
    let root = fixture("stars-view-none");
    let out = root.join("out");
    let o = radar(&root, &["build", "--out", out.to_str().unwrap()]);
    assert!(o.status.success(), "{}", stdout(&o));
    let en = fs::read_to_string(out.join("index.html")).unwrap();
    assert!(!en.contains("class=\"rising\""));
    let json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(out.join("tools.json")).unwrap()).unwrap();
    assert!(json.get("gain_window").is_none());
}

#[test]
fn build_with_favicons_shows_image_or_initial() {
    let root = fixture("favicons");
    let icons = root.join("icons");
    fs::create_dir_all(&icons).unwrap();
    fs::write(icons.join("alpha.png"), [0x89, b'P', b'N', b'G']).unwrap();
    fs::write(
        icons.join("manifest.json"),
        r#"{"alpha":{"file":"alpha.png","source":"https://a.example/i.png","kind":"html","fetched_at":"2026-11-02T00:00:00Z","error":null},
            "beta":{"file":null,"source":null,"kind":null,"fetched_at":"2026-11-02T00:00:00Z","error":"dns"}}"#,
    )
    .unwrap();
    let out = root.join("out");
    let o = radar(
        &root,
        &[
            "build",
            "--base-url",
            "/x/",
            "--out",
            out.to_str().unwrap(),
            "--favicons",
            icons.to_str().unwrap(),
        ],
    );
    assert!(o.status.success(), "{:?}", o);
    assert!(out.join("favicons/alpha.png").is_file());
    assert!(!out.join("favicons/beta.png").exists());
    let en = fs::read_to_string(out.join("index.html")).unwrap();
    assert!(en.contains(
        "<img src=\"/x/favicons/alpha.png\" width=\"32\" height=\"32\" loading=\"lazy\" alt=\"\""
    ));
    // beta has no icon: its initial in a circle, and no favicon <img>.
    // (The header logo is an <img> too, so only count favicon images.)
    assert_eq!(en.matches("<img src=\"/x/favicons/").count(), 1);
    assert!(en.contains("class=\"fav-i\"") && en.contains(">B</span>"));
    assert!(en.contains("\"favicon\":\"/x/favicons/alpha.png\""));
}

#[test]
fn build_shows_works_with_and_platform_columns() {
    let root = fixture("works_with");
    edit(&root.join("data/tags.toml"), |s| {
        s.to_owned()
            + "\n[[facet]]\n\
             id = \"works-with\"\n\
             label = { en = \"Works with\", ja = \"対応エージェント\" }\n\
             min = 0\n\n\
             [[facet.tag]]\n\
             id = \"works-with-claude-code\"\n\
             label = { en = \"Claude Code\", ja = \"Claude Code\" }\n\
             description = { en = \"Claude Code d\", ja = \"Claude Code 説明\" }\n"
    });
    edit(&root.join("data/tools/alpha.toml"), |s| {
        s.replace(
            "tags = [\"coding-agent\", \"sandbox\", \"cli\", \"parallel\"]",
            "tags = [\"coding-agent\", \"sandbox\", \"cli\", \"parallel\", \"works-with-claude-code\"]",
        )
        .replace("platforms = [\"linux\"]", "platforms = [\"linux\", \"macos\"]")
    });
    edit(&root.join("data/tools/beta.toml"), |s| {
        s.replace("platforms = [\"linux\"]", "platforms = [\"unspecified\"]")
    });
    let out = root.join("out");
    let o = radar(
        &root,
        &["build", "--base-url", "/x/", "--out", out.to_str().unwrap()],
    );
    assert!(o.status.success(), "{:?}", o);

    // The table row of one tool, from its `<tr>` to its `</tr>`.
    let row = |html: &str, id: &str| {
        let start = html.find(&format!("<tr data-id=\"{id}\">")).unwrap();
        let end = start + html[start..].find("</tr>").unwrap();
        html[start..end].to_string()
    };
    let en = fs::read_to_string(out.join("index.html")).unwrap();
    assert!(en.contains("<th class=\"col-works\">"));
    assert!(en.contains("<th class=\"col-platforms\">"));
    let alpha = row(&en, "alpha");
    // Works-with: the fixture's tag has no `short`, so the tile shows its label.
    let claude = "<a class=\"mark\" href=\"/x/?tag=works-with-claude-code\" title=\"Claude Code\" aria-label=\"Claude Code\">Claude Code</a>";
    assert!(alpha.contains(claude), "{alpha}");
    // Platforms: six tiles in a fixed order. Listed ones are links, unlisted ones dimmed spans.
    let mac = "<a class=\"mark\" href=\"/x/?platform=macos\" title=\"macOS\" aria-label=\"macOS\">macOS</a>";
    let linux = "<a class=\"mark\" href=\"/x/?platform=linux\" title=\"Linux\" aria-label=\"Linux\">Linux</a>";
    let windows = "<span class=\"mark mark-off\" title=\"Windows (not listed)\" aria-label=\"Windows (not listed)\">Windows</span>";
    let web = "<span class=\"mark mark-off\" title=\"Web (not listed)\" aria-label=\"Web (not listed)\">Web</span>";
    let ios = "<span class=\"mark mark-off\" title=\"iOS (not listed)\" aria-label=\"iOS (not listed)\">iOS</span>";
    let android = "<span class=\"mark mark-off\" title=\"Android (not listed)\" aria-label=\"Android (not listed)\">Android</span>";
    let at: Vec<usize> = [mac, windows, linux, web, ios, android]
        .iter()
        .map(|m| {
            alpha
                .find(m)
                .unwrap_or_else(|| panic!("missing {m}: {alpha}"))
        })
        .collect();
    assert!(at.windows(2).all(|w| w[0] < w[1]), "wrong order: {alpha}");
    // 1 works-with tile + 2 listed platforms are links; 4 unlisted platforms are dimmed.
    assert_eq!(alpha.matches("class=\"mark\"").count(), 3, "{alpha}");
    assert_eq!(
        alpha.matches("class=\"mark mark-off\"").count(),
        4,
        "{alpha}"
    );
    let beta = row(&en, "beta");
    assert!(beta.contains("<td class=\"col-platforms muted\">Not stated</td>"));
    assert!(!beta.contains("class=\"mark"));
    assert!(beta.contains("<td class=\"col-works muted\">—</td>"));

    let ja = fs::read_to_string(out.join("ja/index.html")).unwrap();
    assert!(ja.contains("対応エージェント"));
    assert!(ja.contains("言及なし"));
    assert!(ja.contains("Windows（記載なし）"));
}

#[test]
fn issue_form_categories_are_checked_against_tags() {
    let root = fixture("issue_form");
    // No form in the fixture: nothing to check.
    assert!(radar(&root, &["validate"]).status.success());
    let form = root.join(".github/ISSUE_TEMPLATE/suggest-tool.yml");
    fs::create_dir_all(form.parent().unwrap()).unwrap();
    let write = |opts: &str| {
        fs::write(
            &form,
            format!("body:\n  - type: dropdown\n    id: category\n    attributes:\n      options:\n{opts}"),
        )
        .unwrap()
    };
    write(
        "        - Coding agent\n        - Sandbox\n        - Memory\n        - Gateway\n        - Not sure / わからない\n",
    );
    assert!(radar(&root, &["validate"]).status.success());
    write("        - Coding agent\n        - Not sure / わからない\n");
    let o = radar(&root, &["validate"]);
    assert!(!o.status.success());
    let out = stdout(&o);
    assert!(out.contains("suggest-tool.yml"), "{out}");
    assert!(out.contains("        - Gateway"), "{out}");
}

fn write_faq(root: &Path, text: &str) {
    fs::write(root.join("data/faq.toml"), text).unwrap();
}

#[test]
fn build_renders_seo_head() {
    let root = fixture("seo");
    let out = root.join("out");
    let o = radar(
        &root,
        &["build", "--base-url", "/x/", "--out", out.to_str().unwrap()],
    );
    assert!(o.status.success(), "{:?}", o);
    for file in ["index.html", "ja/index.html"] {
        let html = fs::read_to_string(out.join(file)).unwrap();
        assert!(html.contains("<meta name=\"description\""), "{file}");
        assert!(html.contains("property=\"og:title\""), "{file}");
        assert_eq!(html.matches("<h1").count(), 1, "{file}");
        let json = html
            .split("<script type=\"application/ld+json\">")
            .nth(1)
            .and_then(|s| s.split("</script>").next())
            .unwrap_or_else(|| panic!("{file}: no ld+json"));
        let v: serde_json::Value = serde_json::from_str(json).unwrap();
        let types: Vec<&str> = v["@graph"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|n| n["@type"].as_str())
            .collect();
        assert!(
            types.contains(&"WebSite") && types.contains(&"Dataset"),
            "{types:?}"
        );
    }
    let sitemap = fs::read_to_string(out.join("sitemap.xml")).unwrap();
    assert!(
        sitemap.contains("<loc>https://asugawara.github.io/x/</loc>")
            && sitemap.contains("<loc>https://asugawara.github.io/x/ja/</loc>"),
        "{sitemap}"
    );
    let removed = fs::read_to_string(out.join("removed/index.html")).unwrap();
    assert!(!removed.contains("application/ld+json"));
}

#[test]
fn build_renders_faq_from_data() {
    let root = fixture("faq");
    edit(&root.join("data/tools/alpha.toml"), |s| {
        format!("{s}repo = \"o/alpha\"\n")
    });
    edit(&root.join("data/tools/beta.toml"), |s| {
        format!("{s}repo = \"o/beta\"\n")
    });
    fs::write(
        root.join("enrich.json"),
        r#"{"o/alpha": {"stars": 50, "pushed_at": "2026-11-01T00:00:00Z", "archived": false, "license": "MIT"}, "o/beta": {"stars": 900, "pushed_at": "2026-11-01T00:00:00Z", "archived": false, "license": "MIT"}}"#,
    )
    .unwrap();
    write_faq(
        &root,
        r#"
[[faq]]
id = "clis"
query = "tag=cli&sort=-stars"
question.en = "Which CLIs are popular?"
question.ja = "人気の CLI は？"
answer.en = "Top: {top}. {n} tools as of {date}, {total} in all."
answer.ja = "上位: {top}（{n} 件、{date} 時点、全 {total} 件）。"

[[faq]]
id = "nothing"
query = "tag=parallel&tag=memory"
question.en = "Zero match question?"
question.ja = "該当なし"
answer.en = "Never shown {n}"
answer.ja = "表示されない {n}"
"#,
    );
    let out = root.join("out");
    let o = radar(
        &root,
        &[
            "build",
            "--base-url",
            "/x/",
            "--out",
            out.to_str().unwrap(),
            "--enrich",
            root.join("enrich.json").to_str().unwrap(),
        ],
    );
    assert!(o.status.success(), "{} {:?}", stdout(&o), o);
    assert!(stdout(&o).contains("faq nothing: no tools match; skipped"));
    let en = fs::read_to_string(out.join("index.html")).unwrap();
    let ja = fs::read_to_string(out.join("ja/index.html")).unwrap();
    assert!(
        en.contains("Top: Beta (900 stars) and Alpha (50 stars). 2 tools as of"),
        "{en}"
    );
    assert!(en.contains("<h3>Which CLIs are popular?</h3>"), "{en}");
    // askama escapes the `&` of the href as `&#38;`.
    assert!(
        en.contains("href=\"/x/?tag=cli&#38;sort=-stars\">See all 2</a>"),
        "{en}"
    );
    assert!(!en.contains("Zero match question?"), "{en}");
    assert!(ja.contains("Beta（★900）、Alpha（★50）"), "{ja}");
    assert!(
        ja.contains("href=\"/x/ja/?tag=cli&#38;sort=-stars\">"),
        "{ja}"
    );
    assert!(!ja.contains("表示されない"), "{ja}");
}

#[test]
fn validate_rejects_bad_faq() {
    let cases = [
        (
            "placeholder",
            "[[faq]]\nid = \"bad\"\nquestion.en = \"Q\"\nquestion.ja = \"Q\"\nanswer.en = \"A {foo}\"\nanswer.ja = \"A\"\n",
        ),
        (
            "query",
            "[[faq]]\nid = \"bad\"\nquery = \"tag=nope-tag\"\nquestion.en = \"Q\"\nquestion.ja = \"Q\"\nanswer.en = \"A {top}\"\nanswer.ja = \"A {top}\"\n",
        ),
        (
            "missing",
            "[[faq]]\nid = \"bad\"\nquestion.en = \"Q\"\nquestion.ja = \"Q\"\nanswer.en = \"A\"\n",
        ),
    ];
    for (name, text) in cases {
        let root = fixture(&format!("faq-bad-{name}"));
        write_faq(&root, text);
        let o = radar(&root, &["validate"]);
        let msg = format!("{}{}", stdout(&o), String::from_utf8_lossy(&o.stderr));
        assert_eq!(o.status.code(), Some(1), "{name}: {msg}");
        assert!(msg.contains("data/faq.toml"), "{name}: {msg}");
    }
}

#[test]
fn build_emits_site_verification_meta() {
    let root = fixture("verify");
    edit(&root.join("site.toml"), |s| {
        format!("{s}google_site_verification = \"abcdefghij_-12\"\n")
    });
    let out = root.join("out");
    let o = radar(
        &root,
        &["build", "--base-url", "/x/", "--out", out.to_str().unwrap()],
    );
    assert!(o.status.success(), "{:?}", o);
    let en = fs::read_to_string(out.join("index.html")).unwrap();
    assert!(
        en.contains("<meta name=\"google-site-verification\" content=\"abcdefghij_-12\">"),
        "{en}"
    );
    for (i, line) in [
        r#"google_site_verification = "abcdefghij\"x""#,
        r#"google_site_verification = "abcdefghij<x""#,
    ]
    .into_iter()
    .enumerate()
    {
        let root = fixture(&format!("verify-bad-{i}"));
        edit(&root.join("site.toml"), |s| format!("{s}{line}\n"));
        let o = radar(
            &root,
            &["build", "--base-url", "/x/", "--out", out.to_str().unwrap()],
        );
        assert!(!o.status.success(), "{line}");
        assert!(
            String::from_utf8_lossy(&o.stderr).contains("google_site_verification"),
            "{:?}",
            o
        );
    }
}

/// The `basic` fixture plus a works-with facet, an empty category and more tools:
/// claude-code x coding-agent has 3 visible tools (plus a hidden one), claude-code x sandbox 2.
fn landing_fixture(name: &str) -> PathBuf {
    let root = fixture(name);
    // A category tag nobody uses: it gets no page.
    edit(&root.join("data/tags.toml"), |s| {
        s.replace(
            "[[facet]]\nid = \"interface\"",
            "  [[facet.tag]]\n  id = \"observability\"\n  label = { en = \"Observability\", ja = \"オブザーバビリティ\" }\n  description = { en = \"Observability d\", ja = \"オブザーバビリティ 説明\" }\n\n[[facet]]\nid = \"interface\"",
        )
    });
    edit(&root.join("data/tags.toml"), |s| {
        s.to_owned()
            + "\n[[facet]]\nid = \"works-with\"\nlabel = { en = \"Works with\", ja = \"対応エージェント\" }\nmin = 0\n\n\
               [[facet.tag]]\nid = \"works-with-claude-code\"\nlabel = { en = \"Claude Code\", ja = \"Claude Code\" }\n\
               description = { en = \"Claude Code d\", ja = \"Claude Code 説明\" }\n\n\
               [[facet.tag]]\nid = \"works-with-codex\"\nlabel = { en = \"Codex\", ja = \"Codex\" }\n\
               description = { en = \"Codex d\", ja = \"Codex 説明\" }\n"
    });
    let tool = |id: &str, name: &str, tags: &str, extra: &str| {
        fs::write(
            root.join(format!("data/tools/{id}.toml")),
            format!(
                "name = \"{name}\"\nurl = \"https://{id}.example\"\nrepo = \"o/{id}\"\nsummary.en = \"{name} in English\"\nsummary.ja = \"{name} の日本語説明\"\n\
                 pricing = \"free\"\nopen_source = true\nplatforms = [\"linux\"]\ntags = [{tags}]\nadded = 2026-11-02\n{extra}"
            ),
        )
        .unwrap();
    };
    let wc = "\"works-with-claude-code\"";
    tool(
        "alpha",
        "Alpha",
        &format!("\"coding-agent\", \"sandbox\", \"cli\", {wc}"),
        "[links]\nhn = \"https://news.ycombinator.com/item?id=1\"\n",
    );
    tool(
        "gamma",
        "Gamma",
        &format!("\"coding-agent\", \"sandbox\", \"cli\", {wc}"),
        "",
    );
    tool(
        "delta",
        "Delta",
        &format!("\"coding-agent\", \"cli\", {wc}"),
        "",
    );
    tool(
        "eps",
        "Eps",
        "\"coding-agent\", \"memory\", \"cli\", \"works-with-codex\"",
        "",
    );
    tool(
        "zeta",
        "Zeta",
        &format!("\"coding-agent\", \"cli\", {wc}"),
        "status = \"hidden\"\nhidden_reason = \"url: 404\"\nhidden_since = 2026-11-05\n",
    );
    fs::write(
        root.join("enrich.json"),
        r#"{"o/alpha": {"stars": 50, "pushed_at": "2026-11-01T00:00:00Z", "archived": false},
            "o/gamma": {"stars": 900, "pushed_at": "2026-11-01T00:00:00Z", "archived": false},
            "o/delta": {"stars": 7, "pushed_at": "2026-11-01T00:00:00Z", "archived": false},
            "o/eps": {"stars": 300, "pushed_at": "2026-11-01T00:00:00Z", "archived": false}}"#,
    )
    .unwrap();
    root
}

fn build_landing(name: &str) -> PathBuf {
    let root = landing_fixture(name);
    let out = root.join("out");
    let o = radar(
        &root,
        &[
            "build",
            "--base-url",
            "/x/",
            "--out",
            out.to_str().unwrap(),
            "--enrich",
            root.join("enrich.json").to_str().unwrap(),
        ],
    );
    assert!(
        o.status.success(),
        "{} {}",
        stdout(&o),
        String::from_utf8_lossy(&o.stderr)
    );
    out
}

fn read(out: &Path, rel: &str) -> String {
    fs::read_to_string(out.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

#[test]
fn build_writes_tag_pages_only_for_tags_with_visible_tools() {
    let out = build_landing("landing_tags");
    for p in [
        "tags/coding-agent/index.html",
        "ja/tags/coding-agent/index.html",
        "tags/works-with-claude-code/index.html",
        "ja/tags/works-with-codex/index.html",
        "tags/sandbox/index.html",
    ] {
        assert!(out.join(p).exists(), "missing {p}");
    }
    // Defined but without a tool; gateway/interface/capability tags are not page tags.
    for p in [
        "tags/observability",
        "ja/tags/observability",
        "tags/cli",
        "tags/parallel",
    ] {
        assert!(!out.join(p).exists(), "{p} should not be built");
    }
    let en = read(&out, "tags/coding-agent/index.html");
    let ja = read(&out, "ja/tags/coding-agent/index.html");
    // No i18n key for the fixture's tags: the label is the heading, never `[[key]]`.
    assert!(en.contains("<h1>Coding agent</h1>"), "{en}");
    assert!(
        en.contains("Coding agent: 4 tools compared - agent-radar"),
        "{en}"
    );
    assert!(
        ja.contains("コーディングエージェント 4 件の比較 - agent-radar"),
        "{ja}"
    );
    assert!(
        en.contains("Coding agent d. 4 tools including Gamma, Eps and Alpha, with pricing, platforms and GitHub stars. Updated "),
        "{en}"
    );
    assert!(
        ja.contains("コーディングエージェント 説明。Gamma、Eps、Alpha など 4 件を"),
        "{ja}"
    );
    // Most stars first; the hidden tool is not listed.
    let order: Vec<usize> = ["Gamma", "Eps", "Alpha", "Delta"]
        .iter()
        .map(|n| {
            en.find(&format!(">{n}</a>"))
                .unwrap_or_else(|| panic!("{n}"))
        })
        .collect();
    assert!(order.windows(2).all(|w| w[0] < w[1]), "{order:?}");
    assert!(!en.contains("Zeta"));
    assert_eq!(en.matches("<tr data-id").count(), 4);
    // Static table: no sort controls; names link to the tool page; badges to the tag pages.
    assert!(
        en.contains("<a class=\"tool-name\" href=\"/x/tools/gamma/\">Gamma</a>"),
        "{en}"
    );
    assert!(
        en.contains("class=\"badge badge-category\" href=\"/x/tags/sandbox/\""),
        "{en}"
    );
    assert!(
        en.contains("class=\"mark\" href=\"/x/tags/works-with-claude-code/\""),
        "{en}"
    );
    assert!(en.contains("href=\"/x/?platform=linux\""), "{en}");
    assert!(!en.contains("aria-sort") && !en.contains("colfilter"));
    assert!(
        en.contains("class=\"repo-link\" href=\"https://github.com/o/gamma\""),
        "{en}"
    );
    assert!(
        en.contains("Breadcrumb") && en.contains("href=\"/x/\">agent-radar</a>"),
        "{en}"
    );
    assert!(en.contains("See all 5 tools"), "{en}");
    assert!(
        ja.contains("全 5 件を見る") && ja.contains("href=\"/x/ja/tools/gamma/\""),
        "{ja}"
    );
    assert!(!en.contains("[[") && !ja.contains("[["));
}

#[test]
fn build_writes_combination_pages_only_with_three_tools() {
    let out = build_landing("landing_combo");
    let en = read(&out, "tags/works-with-claude-code/coding-agent/index.html");
    let ja = read(
        &out,
        "ja/tags/works-with-claude-code/coding-agent/index.html",
    );
    assert!(en.contains("<h1>Coding agent for Claude Code</h1>"), "{en}");
    assert!(
        en.contains("Coding agent for Claude Code: 3 compared - agent-radar"),
        "{en}"
    );
    assert!(
        ja.contains("<h1>Claude Code 向けのコーディングエージェント</h1>"),
        "{ja}"
    );
    assert!(
        ja.contains("Claude Code 向けのコーディングエージェント 3 件の比較 - agent-radar"),
        "{ja}"
    );
    assert_eq!(en.matches("<tr data-id").count(), 3);
    // 2 tools (claude-code x sandbox), a different agent (codex x coding-agent: 1) -> no page.
    for p in [
        "tags/works-with-claude-code/sandbox",
        "ja/tags/works-with-claude-code/sandbox",
        "tags/works-with-codex/coding-agent",
    ] {
        assert!(!out.join(p).exists(), "{p} should not be built");
    }
    // Both parents link to the combination page.
    for p in [
        "tags/works-with-claude-code/index.html",
        "tags/coding-agent/index.html",
    ] {
        let html = read(&out, p);
        assert!(
            html.contains("href=\"/x/tags/works-with-claude-code/coding-agent/\"")
                && html.contains("Coding agent for Claude Code"),
            "{p}"
        );
    }
    assert!(
        !read(&out, "tags/sandbox/index.html").contains("/x/tags/works-with-claude-code/sandbox/")
    );
}

#[test]
fn build_writes_tool_pages_with_ranked_similar_tools() {
    let out = build_landing("landing_tools");
    for p in [
        "tools/alpha/index.html",
        "ja/tools/alpha/index.html",
        "tools/eps/index.html",
    ] {
        assert!(out.join(p).exists(), "missing {p}");
    }
    assert!(!out.join("tools/zeta").exists() && !out.join("ja/tools/zeta").exists());
    let en = read(&out, "tools/alpha/index.html");
    assert!(
        en.contains("<h1>Alpha</h1>") && en.contains("Alpha in English"),
        "{en}"
    );
    assert!(en.contains("<title>Alpha: features, pricing and alternatives - agent-radar</title>"));
    assert!(
        en.contains("href=\"https://alpha.example\"")
            && en.contains("href=\"https://github.com/o/alpha\"")
    );
    assert!(en.contains("href=\"https://news.ycombinator.com/item?id=1\""));
    assert!(
        en.contains("<dt>Stars</dt><dd>50</dd>")
            && en.contains("<dt>Added</dt><dd>2026-11-02</dd>"),
        "{en}"
    );
    assert!(
        en.contains("href=\"/x/tags/works-with-claude-code/\""),
        "{en}"
    );
    assert!(en.contains("Similar tools and alternatives"));
    // Alpha has coding-agent + sandbox. Gamma shares both (2) and ranks first; then one shared
    // category: Delta and Eps share only coding-agent, Delta also works with Claude Code
    // (works-with tie-break) so it precedes Eps, which has more stars.
    let similar = &en[en.find("class=\"similar-list\"").unwrap()..];
    let order: Vec<usize> = ["Gamma", "Delta", "Eps"]
        .iter()
        .map(|n| {
            similar
                .find(&format!("\">{n}</a>"))
                .unwrap_or_else(|| panic!("{n}"))
        })
        .collect();
    assert!(order.windows(2).all(|w| w[0] < w[1]), "{similar}");
    assert!(similar.contains("href=\"/x/tools/gamma/\"") && similar.contains("Gamma in English"));
    assert!(!similar.contains("Zeta") && !similar.contains(">Alpha<"));
    // Beta (memory/gateway) shares no category with Alpha.
    assert!(!similar.contains("Beta in English"));
    let ja = read(&out, "ja/tools/alpha/index.html");
    assert!(
        ja.contains("<title>Alpha の機能・料金・代替ツール - agent-radar</title>"),
        "{ja}"
    );
    assert!(
        ja.contains("似ているツール・代替ツール") && ja.contains("href=\"/x/ja/tools/gamma/\"")
    );
    // Eps has no HN link. Beta shares its `memory` category; with no stars it comes last.
    let eps = read(&out, "tools/eps/index.html");
    assert!(!eps.contains("Hacker News"));
    let similar = &eps[eps.find("class=\"similar-list\"").unwrap()..];
    assert!(
        similar.find("Gamma").unwrap() < similar.find("Beta").unwrap(),
        "{similar}"
    );
    assert!(
        similar.rfind("Beta").unwrap() > similar.rfind("Delta").unwrap(),
        "{similar}"
    );
}

#[test]
fn landing_pages_are_static_and_have_their_own_head() {
    let out = build_landing("landing_head");
    let pages = [
        ("tags/coding-agent/", "TAG"),
        ("tags/works-with-claude-code/coding-agent/", "TAG"),
        ("tools/alpha/", "TOOL"),
    ];
    for (path, kind) in pages {
        for (lang, prefix) in [("en", ""), ("ja", "ja/")] {
            let html = read(&out, &format!("{prefix}{path}index.html"));
            // No table UI and no embedded data.
            assert!(
                !html.contains("site-data")
                    && !html.contains("radar_web")
                    && !html.contains("type=\"module\""),
                "{prefix}{path} is not static"
            );
            let en_url = format!("https://asugawara.github.io/x/{path}");
            let ja_url = format!("https://asugawara.github.io/x/ja/{path}");
            let own = if lang == "ja" { &ja_url } else { &en_url };
            assert!(
                html.contains(&format!("rel=\"canonical\" href=\"{own}\"")),
                "{prefix}{path}"
            );
            assert!(
                html.contains(&format!("hreflang=\"en\" href=\"{en_url}\"")),
                "{prefix}{path}"
            );
            assert!(
                html.contains(&format!("hreflang=\"ja\" href=\"{ja_url}\"")),
                "{prefix}{path}"
            );
            assert!(
                html.contains(&format!("property=\"og:url\" content=\"{own}\"")),
                "{prefix}{path}"
            );
            // JSON-LD: breadcrumb always; item list or software application, never ratings.
            let ld = &html[html.find("application/ld+json").unwrap()..];
            let ld = &ld[ld.find('>').unwrap() + 1..ld.find("</script>").unwrap()];
            let json: serde_json::Value = serde_json::from_str(ld).unwrap();
            let graph = json["@graph"].as_array().unwrap();
            assert_eq!(graph[0]["@type"], "BreadcrumbList");
            if kind == "TAG" {
                assert_eq!(graph[1]["@type"], "ItemList");
                let first = graph[1]["itemListElement"][0]["url"].as_str().unwrap();
                assert!(first.contains("/x/") && first.contains("tools/"), "{first}");
            } else {
                assert_eq!(graph[1]["@type"], "SoftwareApplication");
                assert_eq!(graph[1]["applicationCategory"], "DeveloperApplication");
                assert_eq!(graph[1]["operatingSystem"], "Linux");
            }
            assert!(!html.contains("aggregateRating") && !html.contains("\"review\""));
        }
    }
}

#[test]
fn sitemap_lists_every_landing_page_in_both_languages() {
    let out = build_landing("landing_sitemap");
    let sitemap = read(&out, "sitemap.xml");
    let base = "https://asugawara.github.io/x/";
    for path in [
        "",
        "ja/",
        "tags/coding-agent/",
        "ja/tags/coding-agent/",
        "tags/works-with-claude-code/coding-agent/",
        "ja/tags/works-with-claude-code/coding-agent/",
        "tools/alpha/",
        "ja/tools/eps/",
    ] {
        assert!(
            sitemap.contains(&format!("<loc>{base}{path}</loc>")),
            "missing {path}"
        );
    }
    // Not the removed page, not hidden tools, not pages that are not built.
    for path in [
        "removed/",
        "tools/zeta/",
        "tags/observability/",
        "tags/works-with-claude-code/sandbox/",
    ] {
        assert!(
            !sitemap.contains(&format!("{base}{path}")),
            "{path} should not be listed"
        );
    }
    // Every URL in the sitemap exists as a file.
    let mut n = 0;
    for loc in sitemap.split("<loc>").skip(1) {
        let url = loc.split("</loc>").next().unwrap();
        let rel = url.strip_prefix(base).unwrap();
        assert!(out.join(rel).join("index.html").exists(), "{rel}");
        n += 1;
    }
    // 2 roots + 6 tags + 1 combination + 5 tools (hidden Zeta left out)... in 2 languages.
    assert_eq!(n, 2 * (1 + 6 + 1 + 5), "{sitemap}");
    assert_eq!(sitemap.matches("<lastmod>").count(), n);
}
