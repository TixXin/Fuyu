use fuyu_plugin::view::{
    Align, Button, Node, Opt, Radius, Row, SendWhen, Size, Tone, badge, button, choice, column,
    empty, icon, image, input, list, metric, row, row_item, text, toast, viewer,
};
use fuyu_plugin::Env;

use crate::community::{
    COMMUNITY_PAGE_URL, CommunityGroup, format_local_datetime, groups_for_locale, is_expired,
    qr_asset,
};
use crate::contributors::{
    CodeContributor, ContributorTier, ContributorsDataset, EntryRef, FilterKind, GroupMember,
    ISSUES_NEW_URL, IssueReporter, PROJECT_REPO_URL, feedback_breakdown, format_count,
    github_profile_url, website_community_url,
};
use crate::{About, Act, ImageStatus, ListStatus, Notice};

pub const SEARCH_INPUT: &str = "contributors-search";
pub const CONTRIBUTORS_LIST: &str = "contributors";

pub fn community(plugin: &About, env: &Env) -> Node {
    let mut page = column([Node::from(
        row([
            Node::from(text(env.t("community.title")).bold().size(Size::L).grow()),
            button(env.t("community.refresh"))
                .icon("refresh-cw")
                .busy(plugin.list_status == ListStatus::Loading)
                .on(Act::Refresh)
                .into(),
        ])
        .align(Align::Between)
        .gap(Size::S)
        .wrap(),
    )])
    .gap(Size::M);

    if let Some(notice) = &plugin.notice {
        page = page.push(notice_node(notice, env));
    }

    let groups_all = plugin.active_groups();
    let groups = groups_for_locale(groups_all, env.locale());

    if let Some(viewing_id) = plugin.viewing.as_deref() {
        let zoomable: Vec<&CommunityGroup> = groups
            .iter()
            .copied()
            .filter(|g| g.qr.is_some() && !is_expired(g, env.local_ms()))
            .collect();
        if let Some(index) = zoomable.iter().position(|g| g.id == viewing_id) {
            page = page.push(qr_viewer(plugin, &zoomable, index, env));
            return attach_toast(page, plugin, env).into();
        }
    }

    match plugin.list_status {
        ListStatus::Loading if groups.is_empty() => {
            page = page.push(
                empty(env.t("community.loading"))
                    .kind(fuyu_plugin::view::EmptyKind::Loading),
            );
        }
        ListStatus::Failed if groups.is_empty() => {
            page = page.push(
                empty(env.t("community.failed"))
                    .hint(env.t("community.failedHint"))
                    .kind(fuyu_plugin::view::EmptyKind::Failed)
                    .action(button(env.t("community.retry")).primary().on(Act::Refresh)),
            );
            page = page.push(
                row([button(env.t("community.openPage"))
                    .icon("external-link")
                    .on(Act::OpenUrl(COMMUNITY_PAGE_URL.to_owned()))])
                .wrap(),
            );
        }
        _ if groups.is_empty() => {
            page = page.push(
                empty(env.t("community.empty"))
                    .hint(env.t("community.emptyHint"))
                    .icon("users"),
            );
        }
        _ => {
            if let Some(saved_at) = plugin.offline_saved_at() {
                let time = format_local_datetime(plugin.to_local_ms(saved_at, env));
                page = page.push(
                    row([
                        Node::from(
                            text(env.tf("community.savedAt", &[("time", &time)]))
                                .tone(Tone::Warn)
                                .size(Size::S)
                                .grow(),
                        ),
                        button(env.t("community.retry")).on(Act::Refresh).into(),
                    ])
                    .card()
                    .gap(Size::S)
                    .wrap(),
                );
            }
            for group in groups {
                page = page.push(community_card(plugin, group, env));
            }
        }
    }

    attach_toast(page, plugin, env).into()
}

fn community_card(plugin: &About, group: &CommunityGroup, env: &Env) -> Node {
    let locale = env.locale();
    let name = group.name.pick(locale);
    let app = env.t(group.platform.text_key());
    let expired = is_expired(group, env.local_ms());

    let mut details = Vec::new();
    if let Some(note) = &group.note {
        details.push(note.pick(locale).to_owned());
    }
    details.push(app.to_owned());
    if let Some(num) = &group.number {
        details.push(env.tf("community.number", &[("number", num)]));
    }
    if group.qr.is_some()
        && !expired
        && let Some(date) = &group.expires_at
    {
        details.push(env.tf("community.validUntil", &[("date", date)]));
    }

    let mut body = column([
        Node::from(text(name).bold()),
        text(details.join(" · ")).dim().size(Size::S).into(),
    ])
    .gap(Size::Xs);

    if let Some(file) = group.qr.as_deref() {
        if expired {
            body = body.push(text(env.t("community.expired")).tone(Tone::Warn).size(Size::S));
        } else {
            let status = plugin.image_status(file, group);
            match status {
                ImageStatus::Ready { cached_at } => {
                    let asset = qr_asset(file);
                    let alt = env.tf("community.qrAlt", &[("name", &name)]);
                    body = body.push(
                        row([
                            Node::from(
                                image(asset, alt)
                                    .width(120)
                                    .ratio(1.0)
                                    .contain()
                                    .radius(Radius::Medium)
                                    .on(Act::Zoom(group.id.clone())),
                            ),
                            column([
                                Node::from(
                                    text(env.tf("community.scanHint", &[("app", &app)]))
                                        .dim()
                                        .size(Size::S),
                                ),
                                button(env.t("community.zoom"))
                                    .icon("maximize-2")
                                    .on(Act::Zoom(group.id.clone()))
                                    .into(),
                            ])
                            .gap(Size::S)
                            .into(),
                        ])
                        .gap(Size::M)
                        .wrap(),
                    );
                    if let Some(at) = cached_at
                        && plugin.offline_saved_at().is_none()
                    {
                        let time = format_local_datetime(plugin.to_local_ms(at, env));
                        body = body.push(
                            text(env.tf("community.imageSavedAt", &[("time", &time)]))
                                .dim()
                                .size(Size::Xs),
                        );
                    }
                }
                ImageStatus::Loading => {
                    body = body.push(text(env.t("community.imageLoading")).dim().size(Size::S));
                }
                ImageStatus::TooLarge => {
                    body = body.push(text(env.t("community.imageTooLarge")).tone(Tone::Danger).size(Size::S));
                }
                ImageStatus::Failed => {
                    body = body.push(
                        row([
                            Node::from(
                                text(env.t("community.imageFailed"))
                                    .tone(Tone::Warn)
                                    .size(Size::S),
                            ),
                            button(env.t("community.reloadImage"))
                                .icon("refresh-cw")
                                .on(Act::ReloadImage(group.id.clone()))
                                .into(),
                        ])
                        .gap(Size::S)
                        .wrap(),
                    );
                }
            }
        }
    }

    let mut actions: Vec<Node> = Vec::new();
    if let Some(number) = &group.number {
        actions.push(
            button(env.t("community.copyNumber"))
                .icon("copy")
                .on(Act::CopyNumber(number.clone()))
                .into(),
        );
    }
    if let Some(link) = &group.link {
        actions.push(
            button(env.t("community.openLink"))
                .icon("external-link")
                .on(Act::OpenUrl(link.clone()))
                .into(),
        );
    }
    if !actions.is_empty() {
        body = body.push(row(actions).gap(Size::S).wrap());
    }

    body.card().into()
}

fn qr_viewer(plugin: &About, zoomable: &[&CommunityGroup], index: usize, env: &Env) -> Node {
    let group = zoomable[index];
    let locale = env.locale();
    let name = group.name.pick(locale);
    let app = env.t(group.platform.text_key());
    let many = zoomable.len() > 1;
    let file = group.qr.as_deref().unwrap_or("");
    let ready = matches!(plugin.image_status(file, group), ImageStatus::Ready { .. });

    let mut header = row([Node::from(
        button(env.t("community.close")).icon("arrow-left").on(Act::CloseZoom),
    )])
    .gap(Size::S)
    .align(Align::Between)
    .wrap();

    if many {
        let pos = env.tf(
            "community.position",
            &[("index", &(index + 1)), ("total", &zoomable.len())],
        );
        header = header.push(badge(pos).tone(Tone::Dim));
    }

    let mut box_col = column([Node::from(header), text(name).bold().size(Size::L).into()])
        .gap(Size::S)
        .card();

    if ready {
        let alt = env.tf("community.qrAlt", &[("name", &name)]);
        box_col = box_col.push(viewer(qr_asset(file), alt).height(260));
    } else {
        box_col = box_col.push(text(env.t("community.imageFailed")).tone(Tone::Warn).size(Size::S));
    }

    box_col = box_col.push(
        text(env.tf("community.viewerHint", &[("app", &app)]))
            .dim()
            .size(Size::S),
    );
    if let Some(date) = &group.expires_at {
        box_col = box_col.push(
            text(env.tf("community.validUntil", &[("date", date)]))
                .dim()
                .size(Size::Xs),
        );
    }

    let mut controls: Vec<Node> = vec![
        button(env.t("community.copyImage"))
            .primary()
            .icon("copy")
            .disabled(!ready)
            .on(Act::CopyImage(group.id.clone()))
            .into(),
    ];
    if many {
        controls.push(
            button(env.t("community.prev"))
                .icon("chevron-left")
                .disabled(index == 0)
                .on(Act::StepZoom(-1))
                .into(),
        );
        controls.push(
            button(env.t("community.next"))
                .icon("chevron-right")
                .disabled(index + 1 >= zoomable.len())
                .on(Act::StepZoom(1))
                .into(),
        );
    }
    box_col = box_col.push(row(controls).gap(Size::S).wrap());
    box_col.into()
}

pub fn contributors(plugin: &About, env: &Env) -> Node {
    let dataset = plugin.active_dataset();
    let feedback = feedback_breakdown(dataset);
    let people_sub = env.tf(
        "contributors.statPeopleSub",
        &[
            ("code", &dataset.code_contributors.len()),
            ("reporters", &dataset.reporters.len()),
            ("group", &dataset.group_members.len()),
        ],
    );
    let feedback_sub = env.tf(
        "contributors.statFeedbackSub",
        &[
            ("issues", &format_count(feedback.community_issues)),
            ("group", &format_count(feedback.group_feedback)),
        ],
    );
    let stars_sub = env.tf(
        "contributors.statStarsSub",
        &[
            ("forks", &dataset.stats.forks),
            ("plugins", &dataset.stats.official_plugins),
        ],
    );

    let mut page = column([
        Node::from(
            column([
                Node::from(text(env.t("contributors.title")).bold().size(Size::L)),
                text(env.t("contributors.subtitle")).dim().size(Size::S).into(),
            ])
            .gap(Size::Xs),
        ),
        row([
            Node::from(
                column([
                    Node::from(metric(dataset.total_people()).caption(env.t("contributors.statPeople"))),
                    text(people_sub).dim().size(Size::Xs).into(),
                ])
                .card()
                .gap(Size::Xs),
            ),
            column([
                Node::from(
                    metric(format_count(dataset.stats.total_commits))
                        .caption(env.t("contributors.statCommits")),
                ),
                text(env.t("contributors.statCommitsSub")).dim().size(Size::Xs).into(),
            ])
            .card()
            .gap(Size::Xs)
            .into(),
            column([
                Node::from(
                    metric(format_count(feedback.total))
                        .caption(env.t("contributors.statFeedback")),
                ),
                text(feedback_sub).dim().size(Size::Xs).into(),
            ])
            .card()
            .gap(Size::Xs)
            .into(),
            column([
                Node::from(
                    metric(format_count(dataset.stats.stars))
                        .caption(env.t("contributors.statStars")),
                ),
                text(stars_sub).dim().size(Size::Xs).into(),
            ])
            .card()
            .gap(Size::Xs)
            .into(),
        ])
        .gap(Size::S)
        .wrap()
        .into(),
    ])
    .gap(Size::M);

    if let Some(notice) = &plugin.notice {
        page = page.push(notice_node(notice, env));
    }

    if dataset.is_empty() {
        page = page.push(
            empty(env.t("contributors.emptyDataTitle"))
                .hint(env.t("contributors.emptyDataHint"))
                .icon("users")
                .action(
                    button(env.t("contributors.wallLink"))
                        .primary()
                        .icon("external-link")
                        .on(Act::OpenUrl(website_community_url(env.locale()).to_owned())),
                ),
        );
        return attach_toast(page, plugin, env).into();
    }

    let mut search = input(SEARCH_INPUT, env.t("contributors.searchName"))
        .value(plugin.query.as_str())
        .placeholder(env.t("contributors.searchPlaceholder"))
        .send(SendWhen::Every)
        .on(Act::Search);
    if !plugin.query.is_empty() {
        search = search.after(
            Button::icon_only("x", env.t("contributors.clearSearch")).on(Act::ClearSearch),
        );
    }
    page = page.push(search);

    let opts = FilterKind::ALL.into_iter().map(|kind| {
        let count = dataset.filter_count(kind);
        Opt::new(kind.id(), format!("{} ({count})", env.t(kind.text_key())))
    });
    page = page.push(
        choice(env.t("contributors.filterName"), opts)
            .pick(plugin.filter.id())
            .on(Act::Filter),
    );

    let filtered = &plugin.filtered;
    let mut listing = list(CONTRIBUTORS_LIST, filtered.total())
        .name(env.t("contributors.listName"))
        .keys_from(SEARCH_INPUT);

    if filtered.origin_count > 0 {
        listing = listing.group("origin", env.t("contributors.groupOrigin"), filtered.origin_count);
    }
    if filtered.code_count > 0 {
        listing = listing.group("code", env.t("contributors.groupCode"), filtered.code_count);
    }
    if filtered.reporter_count > 0 {
        listing = listing.group(
            "reporters",
            env.t("contributors.groupReporters"),
            filtered.reporter_count,
        );
    }
    if filtered.group_count > 0 {
        listing = listing.group("group", env.t("contributors.groupMembers"), filtered.group_count);
    }
    if filtered.bot_count > 0 {
        listing = listing.group("bots", env.t("contributors.groupBots"), filtered.bot_count);
    }

    let mut empty_node = empty(env.t("contributors.emptyTitle"))
        .hint(env.t("contributors.emptyHint"))
        .icon("search");
    if plugin.filter != FilterKind::All || !plugin.query.is_empty() {
        empty_node = empty_node.action(button(env.t("contributors.resetFilter")).on(Act::ResetFilter));
    }
    listing = listing.empty(empty_node);
    page = page.push(listing);

    let community_thanks = dataset.community.pick(env.locale());
    if !community_thanks.is_empty() {
        page = page.push(column([text(community_thanks).dim().size(Size::S)]).card());
    }

    page = page.push(
        column([
            Node::from(text(env.t("contributors.ctaTitle")).bold()),
            text(env.t("contributors.ctaDesc")).dim().size(Size::S).into(),
            row([
                button(env.t("contributors.wallLink"))
                    .primary()
                    .icon("globe")
                    .on(Act::OpenUrl(website_community_url(env.locale()).to_owned())),
                button(env.t("contributors.ctaContribute"))
                    .icon("git-branch")
                    .on(Act::OpenUrl(PROJECT_REPO_URL.to_owned())),
                button(env.t("contributors.ctaFeedback"))
                    .icon("message-circle")
                    .on(Act::OpenUrl(ISSUES_NEW_URL.to_owned())),
            ])
            .gap(Size::S)
            .wrap()
            .into(),
        ])
        .card()
        .gap(Size::S),
    );

    let colophon = if dataset.generated_at.is_empty() {
        env.t("contributors.colophonUndated").to_owned()
    } else {
        env.tf("contributors.colophonDated", &[("date", &dataset.generated_at)])
    };
    page = page.push(text(colophon).dim().size(Size::Xs));

    attach_toast(page, plugin, env).into()
}

pub fn contributor_rows(plugin: &About, env: &Env, from: u32, to: u32) -> Vec<Row> {
    let dataset = plugin.active_dataset();
    let entries = &plugin.filtered.entries;
    let start = (from as usize).min(entries.len());
    let end = (to as usize).min(entries.len());
    entries[start..end]
        .iter()
        .filter_map(|entry| build_row(dataset, *entry, env))
        .collect()
}

fn build_row(dataset: &ContributorsDataset, entry: EntryRef, env: &Env) -> Option<Row> {
    match entry {
        EntryRef::Code(idx) => Some(code_row(dataset.code_contributors.get(idx)?, env)),
        EntryRef::Reporter(idx) => Some(reporter_row(dataset.reporters.get(idx)?, env)),
        EntryRef::Group(idx) => Some(group_row(dataset.group_members.get(idx)?, env)),
        EntryRef::Bot(idx) => {
            let bot = dataset.bots.get(idx)?;
            let mut item = row_item(format!("bot:{}", bot.id), bot.name.as_str())
                .lead(icon("bot").tone(Tone::Accent))
                .meta(text(bot.role.pick(env.locale())).dim().size(Size::S))
                .trail(icon("external-link").tone(Tone::Dim))
                .on(Act::OpenUrl(bot.url.clone()));
            let desc = bot.desc.pick(env.locale());
            if !desc.is_empty() {
                item = item.extra(text(desc).dim().size(Size::Xs).lines(2));
            }
            Some(item)
        }
    }
}

fn code_row(person: &CodeContributor, env: &Env) -> Row {
    let locale = env.locale();
    let role = person.role.as_ref().map(|r| r.pick(locale)).unwrap_or_else(|| match person.tier {
        ContributorTier::Origin => env.t("contributors.roleOrigin"),
        ContributorTier::Maintainer => env.t("contributors.roleMaintainer"),
        ContributorTier::Core => env.t("contributors.roleCore"),
        ContributorTier::Code => env.t("contributors.roleCode"),
    });
    let lead_icon = match person.tier {
        ContributorTier::Origin => icon("sparkles").tone(Tone::Warn),
        ContributorTier::Maintainer => icon("crown").tone(Tone::Accent),
        ContributorTier::Core => icon("star").tone(Tone::Info),
        ContributorTier::Code => icon("code-2").tone(Tone::Plain),
    };
    let mut item = row_item(format!("code:{}", person.id), person.login.as_str())
        .lead(lead_icon)
        .meta(badge(role).tone(if matches!(person.tier, ContributorTier::Origin | ContributorTier::Maintainer) {
            Tone::Accent
        } else {
            Tone::Dim
        }))
        .trail(icon("external-link").tone(Tone::Dim))
        .on(Act::OpenUrl(github_profile_url(&person.login)));

    let stat = if person.commits > 0 && person.issues > 0 {
        env.tf(
            "contributors.commitsAndIssues",
            &[
                ("commits", &format_count(person.commits)),
                ("issues", &format_count(person.issues)),
            ],
        )
    } else if person.commits > 0 {
        env.tf("contributors.commits", &[("n", &format_count(person.commits))])
    } else if person.issues > 0 {
        env.tf("contributors.issues", &[("n", &format_count(person.issues))])
    } else {
        String::new()
    };
    if !stat.is_empty() {
        item = item.meta(text(stat).dim().size(Size::S));
    }
    if let Some(summary) = &person.summary {
        let desc = summary.pick(locale);
        if !desc.is_empty() {
            item = item.extra(text(desc).dim().size(Size::Xs).lines(2));
        }
    }
    item
}

fn reporter_row(reporter: &IssueReporter, env: &Env) -> Row {
    let mut item = row_item(format!("reporter:{}", reporter.id), reporter.login.as_str())
        .lead(icon("message-circle").tone(Tone::Info))
        .meta(
            text(env.tf("contributors.issues", &[("n", &format_count(reporter.issues))]))
                .dim()
                .size(Size::S),
        )
        .trail(icon("external-link").tone(Tone::Dim))
        .on(Act::OpenUrl(github_profile_url(&reporter.login)));

    if let Some(summary) = &reporter.summary {
        let desc = summary.pick(env.locale());
        if !desc.is_empty() {
            item = item.extra(text(desc).dim().size(Size::Xs).lines(2));
        }
    } else if !reporter.first_date.is_empty() {
        item = item.meta(
            text(env.tf("contributors.firstSeen", &[("date", &reporter.first_date)]))
                .dim()
                .size(Size::Xs),
        );
    }
    item
}

fn group_row(member: &GroupMember, env: &Env) -> Row {
    let mut item = row_item(format!("group:{}", member.id), member.name.as_str())
        .lead(icon("users").tone(Tone::Good))
        .meta(
            text(env.tf("contributors.feedback", &[("n", &format_count(member.feedback))]))
                .dim()
                .size(Size::S),
        );
    if !member.first_date.is_empty() {
        item = item.meta(
            text(env.tf("contributors.firstSeen", &[("date", &member.first_date)]))
                .dim()
                .size(Size::Xs),
        );
    }
    item
}

fn notice_node(notice: &Notice, env: &Env) -> Node {
    let (msg, tone) = match notice {
        Notice::OpenFailed => (env.t("community.openFailed"), Tone::Danger),
        Notice::CopyFailed => (env.t("community.copyFailed"), Tone::Danger),
        Notice::ImageCopyFailed => (env.t("community.imageCopyFailed"), Tone::Danger),
        Notice::DatasetTooLarge => (env.t("contributors.datasetTooLarge"), Tone::Warn),
    };
    text(msg).tone(tone).size(Size::S).into()
}

fn attach_toast(mut page: fuyu_plugin::view::Stack, plugin: &About, env: &Env) -> fuyu_plugin::view::Stack {
    if let Some(item) = &plugin.toast {
        let label = if item.image {
            env.t("community.imageCopied")
        } else {
            env.t("community.copied")
        };
        page = page.push(toast(item.id.as_str(), label).tone(Tone::Good).gone(Act::ToastGone));
    }
    page
}
