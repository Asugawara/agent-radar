//! Static landing pages: one per tag, one per (works-with × category) pair with enough
//! tools, and one per tool. They carry no table UI (no WASM, no `site-data`).

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::path::Path;

use anyhow::Result;
use askama::Template;
use radar_core::{CATEGORY_FACET, Lang, SiteData, SiteFacet, SiteTag, SiteTool, WORKS_WITH_FACET};

use super::{Ctx, Page, Row, date_part, write};

/// A (works-with, category) page needs at least this many tools.
const COMBO_MIN: usize = 3;
/// "Similar tools" shows at most this many.
const SIMILAR_MAX: usize = 8;
/// The works-with tag that names no agent; it never makes a combination page.
const MODEL_AGNOSTIC: &str = "model-agnostic";

/// Which pages exist, independent of language.
pub struct Plan {
    /// Tag ids (category and works-with facets) with at least one visible tool.
    tags: Vec<String>,
    /// (works-with id, category id) with `COMBO_MIN` or more tools.
    combos: Vec<(String, String)>,
    tools: Vec<String>,
    /// `description` of every tag in `tags.toml`.
    descriptions: BTreeMap<String, Lang>,
}

fn facet<'a>(data: &'a SiteData, id: &str) -> Option<&'a SiteFacet> {
    data.facets.iter().find(|f| f.id == id)
}

/// Visible tools that have every tag in `ids`: most stars first, then by name.
fn tools_with<'a>(data: &'a SiteData, ids: &[&str]) -> Vec<&'a SiteTool> {
    let mut v: Vec<&SiteTool> = data
        .tools
        .iter()
        .filter(|t| ids.iter().all(|id| t.tags.iter().any(|x| x == id)))
        .collect();
    v.sort_by(|a, b| {
        (Reverse(a.stars), a.name.to_lowercase()).cmp(&(Reverse(b.stars), b.name.to_lowercase()))
    });
    v
}

impl Plan {
    pub fn new(data: &SiteData, taxonomy: &radar_core::Taxonomy) -> Plan {
        let tag_ids = |facet_id: &str| -> Vec<String> {
            facet(data, facet_id)
                .map(|f| {
                    f.tags
                        .iter()
                        .filter(|t| !tools_with(data, &[&t.id]).is_empty())
                        .map(|t| t.id.clone())
                        .collect()
                })
                .unwrap_or_default()
        };
        let categories = tag_ids(CATEGORY_FACET);
        let agents = tag_ids(WORKS_WITH_FACET);
        let mut combos = Vec::new();
        for w in agents.iter().filter(|w| *w != MODEL_AGNOSTIC) {
            for c in &categories {
                if tools_with(data, &[w, c]).len() >= COMBO_MIN {
                    combos.push((w.clone(), c.clone()));
                }
            }
        }
        let mut tags = categories;
        tags.extend(agents);
        Plan {
            tags,
            combos,
            tools: data.tools.iter().map(|t| t.id.clone()).collect(),
            descriptions: taxonomy
                .facets
                .iter()
                .flat_map(|f| f.tags.iter())
                .map(|t| (t.id.clone(), t.description.to_lang()))
                .collect(),
        }
    }

    /// The tag's description in `lang`; its label when `tags.toml` has none.
    fn description(&self, tag: &SiteTag, lang: &str) -> String {
        self.descriptions
            .get(&tag.id)
            .map(|d| d.get(lang).to_string())
            .filter(|d| !d.trim().is_empty())
            .unwrap_or_else(|| tag.label.get(lang).to_string())
    }

    /// Paths of every page below the language root.
    pub fn paths(&self) -> Vec<String> {
        let mut v: Vec<String> = self.tags.iter().map(|t| format!("tags/{t}/")).collect();
        v.extend(self.combos.iter().map(|(w, c)| format!("tags/{w}/{c}/")));
        v.extend(self.tools.iter().map(|t| format!("tools/{t}/")));
        v
    }
}

fn find_tag<'a>(data: &'a SiteData, id: &str) -> Option<&'a SiteTag> {
    data.facets
        .iter()
        .flat_map(|f| f.tags.iter())
        .find(|t| t.id == id)
}

/// `Claude Code`'s page heading: the i18n text for the tag, else its label.
fn heading(page: &Page, tag: &SiteTag) -> String {
    page.t_opt(&format!("tag.heading.{}", tag.id))
        .map(str::to_string)
        .unwrap_or_else(|| tag.label.get(&page.lang).to_string())
}

fn plural(page: &Page, tag: &SiteTag) -> String {
    page.t_opt(&format!("tag.plural.{}", tag.id))
        .map(str::to_string)
        .unwrap_or_else(|| tag.label.get(&page.lang).to_string())
}

/// `A, B and C` (en) / `A、B、C` (ja) of the first three names.
fn top3(lang: &str, tools: &[&SiteTool]) -> String {
    let names: Vec<&str> = tools.iter().take(3).map(|t| t.name.as_str()).collect();
    if lang == "ja" {
        return names.join("、");
    }
    match names.as_slice() {
        [] => String::new(),
        [a] => a.to_string(),
        [init @ .., last] => format!("{} and {last}", init.join(", ")),
    }
}

/// `{description}. {n} tools including …`: the lead text and `<meta name="description">`.
fn lead(page: &Page, description: &str, tools: &[&SiteTool]) -> String {
    let description = description.trim().trim_end_matches(['.', '。']);
    page.t("tag.lead")
        .replace("{description}", description)
        .replace("{n}", &tools.len().to_string())
        .replace("{top3}", &top3(&page.lang, tools))
        .replace("{date}", &date_part(&page.generated_at))
}

pub struct Crumb {
    label: String,
    /// `None` for the current page.
    href: Option<String>,
}

pub struct Related {
    pub label: String,
    pub href: String,
    pub count: usize,
}

fn breadcrumb_json(page: &Page, crumbs: &[Crumb], current_path: &str) -> serde_json::Value {
    let items: Vec<serde_json::Value> = crumbs
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let item = c
                .href
                .as_ref()
                .map(|h| format!("{}{h}", page.origin()))
                .unwrap_or_else(|| page.abs_url(current_path));
            serde_json::json!({"@type": "ListItem", "position": i + 1, "name": c.label, "item": item})
        })
        .collect();
    serde_json::json!({"@type": "BreadcrumbList", "itemListElement": items})
}

fn script_json(v: &serde_json::Value) -> Result<String> {
    Ok(serde_json::to_string(v)?.replace('<', "\\u003c"))
}

#[derive(Template)]
#[template(path = "tag.html")]
struct TagPage<'a> {
    page: &'a Page,
    /// Always false: the plain table without the sort/filter controls.
    interactive: bool,
    h1: String,
    lead: String,
    crumbs: Vec<Crumb>,
    rows: Vec<Row>,
    related: Vec<Related>,
    all_label: String,
    all_href: String,
    ld_json: String,
}

pub struct Fact {
    label: String,
    items: Vec<FactItem>,
}

pub struct FactItem {
    text: String,
    href: Option<String>,
}

pub struct ExtLink {
    label: String,
    href: String,
}

pub struct SimilarTool {
    name: String,
    href: String,
    summary: String,
}

#[derive(Template)]
#[template(path = "tool.html")]
struct ToolPage<'a> {
    page: &'a Page,
    name: &'a str,
    summary: &'a str,
    /// The note of the "Outdated" badge; empty when the tool is not Outdated.
    outdated_title: String,
    crumbs: Vec<Crumb>,
    facts: Vec<Fact>,
    links: Vec<ExtLink>,
    similar: Vec<SimilarTool>,
    all_label: String,
    all_href: String,
    ld_json: String,
}

/// One list of the top page ("Browse by category" / "Browse by agent").
pub struct BrowseList {
    pub heading: String,
    pub items: Vec<Related>,
}

/// The two lists below the top page's table: tags with their tool counts.
pub fn browse_lists(page: &Page, ctx: &Ctx, plan: &Plan) -> Vec<BrowseList> {
    [
        (CATEGORY_FACET, "home.by_category"),
        (WORKS_WITH_FACET, "home.by_agent"),
    ]
    .into_iter()
    .filter_map(|(facet_id, key)| {
        let f = facet(ctx.data, facet_id)?;
        let items: Vec<Related> = f
            .tags
            .iter()
            .filter(|t| plan.tags.contains(&t.id))
            .map(|t| Related {
                label: t.label.get(ctx.lang).to_string(),
                href: page.url(&format!("tags/{}/", t.id)),
                count: tools_with(ctx.data, &[&t.id]).len(),
            })
            .collect();
        (!items.is_empty()).then(|| BrowseList {
            heading: page.t(key),
            items,
        })
    })
    .collect()
}

fn item_list(page: &Page, tools: &[&SiteTool]) -> serde_json::Value {
    let items: Vec<serde_json::Value> = tools
        .iter()
        .enumerate()
        .map(|(i, t)| {
            serde_json::json!({
                "@type": "ListItem",
                "position": i + 1,
                "url": page.abs_url(&format!("tools/{}/", t.id)),
            })
        })
        .collect();
    serde_json::json!({"@type": "ItemList", "numberOfItems": tools.len(), "itemListElement": items})
}

fn rows(ctx: &Ctx, page: &Page, tools: &[&SiteTool]) -> Vec<Row> {
    tools.iter().map(|t| ctx.row_with(page, t, true)).collect()
}

/// Writes every landing page of the language `ctx.lang`.
pub fn write_pages(
    out: &Path,
    make_page: &dyn Fn(&str, String) -> Page,
    ctx: &Ctx,
    plan: &Plan,
    total: &str,
) -> Result<()> {
    let prefix = if ctx.lang == "ja" { "ja/" } else { "" };
    let data = ctx.data;
    let home = make_page("", String::new());
    let top = |page: &Page| Crumb {
        label: page.site_title().to_string(),
        href: Some(page.url("")),
    };
    let all_label = home.t("home.see_all").replace("{total}", total);
    let all_href = home.url("");
    let ld = |graph: Vec<serde_json::Value>| {
        script_json(&serde_json::json!({"@context": "https://schema.org", "@graph": graph}))
    };

    for id in &plan.tags {
        let Some(tag) = find_tag(data, id) else {
            continue;
        };
        let tools = tools_with(data, &[id]);
        let path = format!("tags/{id}/");
        let h1 = heading(&home, tag);
        let n = tools.len().to_string();
        let mut page = make_page(
            &path,
            home.t("tag.title")
                .replace("{heading}", &h1)
                .replace("{n}", &n),
        );
        let description = plan.description(tag, ctx.lang);
        let lead = lead(&page, &description, &tools);
        page.description = Some(lead.clone());
        let crumbs = vec![
            top(&page),
            Crumb {
                label: h1.clone(),
                href: None,
            },
        ];
        // Pages that combine this tag with another.
        let related: Vec<Related> = plan
            .combos
            .iter()
            .filter(|(w, c)| w == id || c == id)
            .map(|(w, c)| combo_link(&page, data, w, c))
            .collect();
        let ld_json = ld(vec![
            breadcrumb_json(&page, &crumbs, &path),
            item_list(&page, &tools),
        ])?;
        let html = TagPage {
            page: &page,
            interactive: false,
            h1,
            lead,
            crumbs,
            rows: rows(ctx, &page, &tools),
            related,
            all_label: all_label.clone(),
            all_href: all_href.clone(),
            ld_json,
        }
        .render()?;
        write(out, &format!("{prefix}{path}index.html"), &html)?;
    }

    for (w, c) in &plan.combos {
        let (Some(wt), Some(ct)) = (find_tag(data, w), find_tag(data, c)) else {
            continue;
        };
        let tools = tools_with(data, &[w, c]);
        let path = format!("tags/{w}/{c}/");
        let agent = wt.label.get(ctx.lang).to_string();
        let plural = plural(&home, ct);
        let fill = |s: String| {
            s.replace("{plural}", &plural)
                .replace("{agent}", &agent)
                .replace("{n}", &tools.len().to_string())
        };
        let mut page = make_page(&path, fill(home.t("tag.combo_title")));
        let h1 = fill(home.t("tag.combo_h1"));
        let description = plan.description(ct, ctx.lang);
        let lead = lead(&page, &description, &tools);
        page.description = Some(lead.clone());
        let crumbs = vec![
            top(&page),
            Crumb {
                label: heading(&page, wt),
                href: Some(page.url(&format!("tags/{w}/"))),
            },
            Crumb {
                label: h1.clone(),
                href: None,
            },
        ];
        let related: Vec<Related> = [w, c]
            .into_iter()
            .filter_map(|id| {
                let tag = find_tag(data, id)?;
                Some(Related {
                    label: heading(&page, tag),
                    href: page.url(&format!("tags/{id}/")),
                    count: tools_with(data, &[id]).len(),
                })
            })
            .collect();
        let ld_json = ld(vec![
            breadcrumb_json(&page, &crumbs, &path),
            item_list(&page, &tools),
        ])?;
        let html = TagPage {
            page: &page,
            interactive: false,
            h1,
            lead,
            crumbs,
            rows: rows(ctx, &page, &tools),
            related,
            all_label: all_label.clone(),
            all_href: all_href.clone(),
            ld_json,
        }
        .render()?;
        write(out, &format!("{prefix}{path}index.html"), &html)?;
    }

    for tool in &data.tools {
        let path = format!("tools/{}/", tool.id);
        let summary = tool.summary.get(ctx.lang).to_string();
        let mut page = make_page(&path, home.t("tool.title").replace("{name}", &tool.name));
        page.description = Some(summary.clone());
        let first_category = facet(data, CATEGORY_FACET)
            .and_then(|f| f.tags.iter().find(|t| tool.tags.contains(&t.id)));
        let mut crumbs = vec![top(&page)];
        if let Some(tag) = first_category {
            crumbs.push(Crumb {
                label: tag.label.get(ctx.lang).to_string(),
                href: Some(page.url(&format!("tags/{}/", tag.id))),
            });
        }
        crumbs.push(Crumb {
            label: tool.name.clone(),
            href: None,
        });
        let facts = facts(&page, ctx, tool);
        let links = ext_links(&page, tool);
        let similar: Vec<SimilarTool> = similar_tools(data, tool)
            .into_iter()
            .map(|t| SimilarTool {
                name: t.name.clone(),
                href: page.url(&format!("tools/{}/", t.id)),
                summary: t.summary.get(ctx.lang).to_string(),
            })
            .collect();
        let mut app = serde_json::json!({
            "@type": "SoftwareApplication",
            "name": tool.name,
            "description": summary,
            "url": tool.url,
            "applicationCategory": "DeveloperApplication",
        });
        let systems: Vec<&str> = tool
            .platforms
            .iter()
            .filter(|p| **p != radar_core::Platform::Unspecified)
            .map(|p| os_name(*p))
            .collect();
        if !systems.is_empty() {
            app["operatingSystem"] = systems.join(", ").into();
        }
        let ld_json = ld(vec![breadcrumb_json(&page, &crumbs, &path), app])?;
        let html = ToolPage {
            page: &page,
            name: &tool.name,
            summary: &summary,
            outdated_title: tool.outdated_title(&page.t("ui.outdated_title"), &data.generated_at),
            crumbs,
            facts,
            links,
            similar,
            all_label: all_label.clone(),
            all_href: all_href.clone(),
            ld_json,
        }
        .render()?;
        write(out, &format!("{prefix}{path}index.html"), &html)?;
    }
    Ok(())
}

/// Link to a combination page: its h1 and the number of tools on it.
fn combo_link(page: &Page, data: &SiteData, w: &str, c: &str) -> Related {
    let agent = find_tag(data, w)
        .map(|t| t.label.get(&page.lang).to_string())
        .unwrap_or_default();
    let plural = find_tag(data, c)
        .map(|t| plural(page, t))
        .unwrap_or_default();
    Related {
        label: page
            .t("tag.combo_h1")
            .replace("{plural}", &plural)
            .replace("{agent}", &agent),
        href: page.url(&format!("tags/{w}/{c}/")),
        count: tools_with(data, &[w, c]).len(),
    }
}

fn os_name(p: radar_core::Platform) -> &'static str {
    use radar_core::Platform::*;
    match p {
        Macos => "macOS",
        Windows => "Windows",
        Linux => "Linux",
        Web => "Web",
        Ios => "iOS",
        Android => "Android",
        Unspecified => "",
    }
}

/// `12345` -> `12,345`.
fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// The facts of a tool that the data has: tags per facet, platforms, pricing, open source,
/// stars, last update and the day it was added.
fn facts(page: &Page, ctx: &Ctx, tool: &SiteTool) -> Vec<Fact> {
    let mut out = Vec::new();
    for f in &ctx.data.facets {
        let linked = f.id == CATEGORY_FACET || f.id == WORKS_WITH_FACET;
        let items: Vec<FactItem> = f
            .tags
            .iter()
            .filter(|t| tool.tags.contains(&t.id))
            .map(|t| FactItem {
                text: t.label.get(ctx.lang).to_string(),
                href: linked.then(|| page.url(&format!("tags/{}/", t.id))),
            })
            .collect();
        if !items.is_empty() {
            out.push(Fact {
                label: f.label.get(ctx.lang).to_string(),
                items,
            });
        }
    }
    let plain = |label: String, text: String| Fact {
        label,
        items: vec![FactItem { text, href: None }],
    };
    let platforms: Vec<FactItem> = tool
        .platforms
        .iter()
        .filter(|p| **p != radar_core::Platform::Unspecified)
        .map(|p| FactItem {
            text: page.t(&format!("platform.{}", p.as_str())),
            href: None,
        })
        .collect();
    if !platforms.is_empty() {
        out.push(Fact {
            label: page.t("table.platforms"),
            items: platforms,
        });
    }
    out.push(plain(
        page.t("table.pricing"),
        page.t(&format!("pricing.{}", tool.pricing.as_str())),
    ));
    out.push(plain(
        page.t("tool.open_source"),
        page.t(if tool.open_source {
            "tool.yes"
        } else {
            "tool.no"
        }),
    ));
    if let Some(stars) = tool.stars {
        out.push(plain(page.t("table.stars"), thousands(stars)));
    }
    if let Some(pushed) = tool.pushed_at.as_deref() {
        out.push(plain(page.t("table.updated"), date_part(pushed)));
    }
    out.push(plain(page.t("table.added"), tool.added.clone()));
    out
}

fn ext_links(page: &Page, tool: &SiteTool) -> Vec<ExtLink> {
    let mut out = vec![ExtLink {
        label: page.t("tool.link.official"),
        href: tool.url.clone(),
    }];
    if let Some(repo) = &tool.repo {
        out.push(ExtLink {
            label: page.t("tool.link.github"),
            href: format!("https://github.com/{repo}"),
        });
    }
    if let Some(hn) = tool.links.get("hn") {
        out.push(ExtLink {
            label: page.t("tool.link.hn"),
            href: hn.clone(),
        });
    }
    out
}

/// Up to `SIMILAR_MAX` other tools that share a category tag with `tool`: more shared
/// category tags first, then more shared works-with tags, more stars, and name.
fn similar_tools<'a>(data: &'a SiteData, tool: &SiteTool) -> Vec<&'a SiteTool> {
    let ids = |facet_id: &str| -> Vec<&str> {
        facet(data, facet_id)
            .map(|f| f.tags.iter().map(|t| t.id.as_str()).collect())
            .unwrap_or_default()
    };
    let (categories, agents) = (ids(CATEGORY_FACET), ids(WORKS_WITH_FACET));
    let shared = |other: &SiteTool, of: &[&str]| {
        of.iter()
            .filter(|id| {
                tool.tags.iter().any(|t| t == **id) && other.tags.iter().any(|t| t == **id)
            })
            .count()
    };
    let mut scored: Vec<(usize, usize, &SiteTool)> = data
        .tools
        .iter()
        .filter(|t| t.id != tool.id)
        .map(|t| (shared(t, &categories), shared(t, &agents), t))
        .filter(|(c, _, _)| *c >= 1)
        .collect();
    scored.sort_by(|a, b| {
        (
            Reverse(a.0),
            Reverse(a.1),
            Reverse(a.2.stars),
            a.2.name.to_lowercase(),
        )
            .cmp(&(
                Reverse(b.0),
                Reverse(b.1),
                Reverse(b.2.stars),
                b.2.name.to_lowercase(),
            ))
    });
    scored
        .into_iter()
        .take(SIMILAR_MAX)
        .map(|(_, _, t)| t)
        .collect()
}
