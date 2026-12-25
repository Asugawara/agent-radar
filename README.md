<p align="center"><img src="static/brand/icon-256.png" width="120" alt="agent-radar icon"></p>

<h1 align="center">agent-radar</h1>

<p align="center"><b>Find tools for AI agents.</b><br>Coding agents, MCP servers, agent frameworks, sandboxes and more, in one table you can search and filter.</p>

<p align="center"><a href="https://asugawara.github.io/agent-radar/"><b>Open agent-radar →</b></a></p>

English | [日本語](README.ja.md)

agent-radar is a website that lists tools for building and running AI agents, one row per tool. Each row shows the tool's name and summary, its categories (such as Coding agent, MCP server or Sandbox), pricing, its GitHub stars, and when it was last updated.

It is for developers choosing tools for Claude Code, Codex and other agents. Anyone can suggest or add a tool; see [Add a tool](#add-a-tool).

## What you see

![The agent-radar table of tools, with columns for name, category, works with, platforms, pricing, stars and last updated](docs/images/table.png)

*The English site: one row per tool, with search and filters above the table.*

## What you can do

- **Search.** Type a name, a summary or a tag to find a tool quickly.
- **Filter.** Use the filter buttons on the Category and Pricing headers, or open Filters to narrow by the agent a tool works with (Claude Code, Codex, Gemini CLI, Cursor), interface (CLI, IDE extension, desktop app and more), capability and platform. The works-with and platforms columns show tiles of text in the same places on every row: a tile is filled when the tool's official pages name that agent or platform, and outlined and faded when they do not.
- **Sort.** Click Name, Stars, This week or Updated to sort the table.
- **Rising this week.** Above the table, the 10 tools that gained the most stars in the last week, and a This week column with each tool's gain and a 30-day star line (hidden on phones). A tool's gain is the difference of two daily star records 7 days apart (or the nearest earlier record, up to 10 days); only the top 10 are in the box, and a tool with no record on both days shows "—". Lines are short until the records cover 30 days.
- **FAQ.** Above the table, short answers to common questions (for example, the most-starred MCP servers). Each answer is built from the data: the top tools, the number that match and the date, and "See all" opens the table with that filter.
- **Pages.** The list shows 25 tools per page; 50 or 100 can be chosen under the table. The page and the page size are kept in the address (`page=2`, `per_page=50`), so a link opens the same page; changing a filter, the search, the sort or the page size goes back to the first page.
- **Two languages.** The site is in English at `/` and in Japanese at `/ja/`.
- **Light, dark and phones.** Switch the theme from the header. On a phone, the works-with, platforms, pricing and category columns are hidden and categories appear under each summary.
- **Read marks and saved settings.** Tools you open are marked as read; unread ones show a blue dot. Filter by unread or read under Filters. Read marks, language and theme are saved in your browser.
- **Stalled tools are marked.** A tool whose GitHub repository has had no commits on its default branch for 90 days or more, or is archived, is marked "Outdated" in the table and on its own page. The mark goes away by itself when updates resume.
- **No dead links.** A tool whose site stops responding is hidden and listed on the [Removed tools](https://asugawara.github.io/agent-radar/removed/) page, and it comes back when the site recovers.

## Add a tool

A tool is listed only if it meets the [inclusion policy](docs/inclusion-policy.md).

Three ways, from easiest to most hands-on:

1. **Suggest it.** [Open the suggestion form](https://github.com/Asugawara/agent-radar/issues/new?template=suggest-tool.yml), or use "Suggest a tool" in the site footer. No setup is needed; a maintainer adds the tool.
2. **Create the file on GitHub.** Use "Add a tool" in the site footer. It opens GitHub's new-file screen with a template; rename the file to the tool's id.
3. **Draft it with the CLI.** `cargo run -p radar-cli -- add <URL>` (a GitHub repository or a product page; add `--id <id>` to choose the file name, `--dry-run` to only print) writes `data/tools/<id>.toml` with name, URL, repo, English summary and license filled in. Fill in `summary.ja`, `platforms`, `tags` and check `pricing`, run `cargo run -p radar-cli -- validate`, then open a pull request. A fresh draft fails `validate` until those are filled in.

An example tool file (`data/tools/aider.toml`, without the `favicon` line that is added after a merge):

```toml
name = "Aider"
url = "https://aider.chat"
repo = "Aider-AI/aider"
summary.en = "AI pair programming in your terminal that edits files in your git repo"
summary.ja = "git リポジトリ内のファイルを編集する、ターミナルで使う AI ペアプログラミングツール"
pricing = "free"
open_source = true
platforms = ["macos", "linux", "windows"]
tags = ["coding-agent", "cli", "model-agnostic"]
added = 2026-11-02
```

Use `platforms = ["unspecified"]` when the official pages name no OS; do not guess one.

Allowed tags are listed in [`data/tags.toml`](data/tags.toml). After a merge, stars, last update and the favicon are filled in automatically.

## Development

The site is built in Rust: a static generator and a Rust/WASM table.

Requirements: Rust stable with the `wasm32-unknown-unknown` target (`rustup target add wasm32-unknown-unknown`) and [pre-commit](https://pre-commit.com/). Optional: `gitleaks` and `shellcheck` (the hooks download their own copies; install them only to run the same checks by hand).

```sh
pre-commit install            # installs the pre-commit and pre-push hooks
bash scripts/build-site.sh dist --base-url /
python3 -m http.server 8765 -d dist   # open http://localhost:8765/
```

`build-site.sh` fetches stars and favicons only when `GITHUB_TOKEN` is set / `RADAR_SKIP_FAVICONS` is not `1`; wasm-bindgen-cli is installed under `target/tools` when missing.

The FAQ above the table is in `data/faq.toml`. Each `[[faq]]` entry has an `id`, `question.en/ja` and `answer.en/ja`, and an optional `query` with the table's address keys (`tag`, `sort`, `pricing`, `platform`, for example `tag=mcp-server&sort=-stars`). Optional `top` (default 3) is how many tools `{top}` names. Placeholders: `{top}` (the top tools with their stars), `{n}` (how many tools the query matches), `{total}` (all tools) and `{date}` (the build date). `{top}` and `{n}` need a `query`, and the English and Japanese answers must use the same placeholders. An entry whose query matches no tool is skipped in the build.

When the hooks run:

| Stage | Hook | Runs when |
| --- | --- | --- |
| commit | whitespace, EOF, YAML/TOML, merge-conflict, large-file, line-ending checks | every commit |
| commit | gitleaks, shellcheck | every commit (shellcheck: `*.sh` only) |
| commit | `cargo fmt --check` | `*.rs` changed |
| commit | `radar validate`, `radar fmt --check` | `data/`, `i18n/`, `site.toml` or `.github/ISSUE_TEMPLATE/` changed |
| push | `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` | `*.rs` changed |

Run everything by hand with `pre-commit run --all-files` (add `--hook-stage pre-push` for the slow ones). CI (`.github/workflows/ci.yml`) runs the same checks plus a full site build.

## Deploy

To publish your own copy (for example a fork) on GitHub Pages:

1. Settings → Pages → Source: **GitHub Actions**.
2. `deploy.yml` publishes on every push to `main`. `maintain.yml` runs every 6 hours: it checks links, opens a pull request from the `bot/link-health` branch with any data changes (and starts CI on it), stores link health on the `bot-state` branch and records each repository's star count once per UTC day in `stars.json` on the same branch (a later run on the same day overwrites) and then calls `deploy.yml`. Data changes go live when that pull request is merged.
3. Search Console: for a URL-prefix property, set `google_site_verification` in `site.toml` to the content value of the "HTML tag" method (letters, digits, `-` or `_`, 10 to 100 characters). The build then adds the `google-site-verification` meta tag. The build also writes `sitemap.xml` with the two language roots.

## License

MIT (code and data). See [LICENSE](LICENSE).

Icons: Lucide (ISC). See [static/icons/LICENSE](static/icons/LICENSE).
