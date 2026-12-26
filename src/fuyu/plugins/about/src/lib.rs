pub mod community;
pub mod contributors;
mod fetch;
pub mod page;
pub mod services;

use std::collections::{BTreeMap, BTreeSet};

use fuyu_plugin::api::{Caller, Edit};
use fuyu_plugin::view::Row;
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Point, Surface, Texts, export};
use fuyu_system_input::clipboard::{Content as ClipContent, Write};
use fuyu_system_integration::shell::Open;
use serde::{Deserialize, Serialize};

use crate::community::{
    CommunityCache, CommunityGroup, CommunitySource, ImageKind, LegacyCommunityCopy,
    groups_for_locale, is_expired, parse_https_url,
};
use crate::contributors::{
    ContributorsDataset, FilterKind, FilteredContributors, PACED_THRESHOLD, bundled_dataset,
    filter_contributors, filter_contributors_paced,
};
use crate::fetch::{
    ExternalDataset, FetchedList, ImageError, copy_qr_image, fetch_community_list, fetch_qr_image,
    import_legacy_copy, load_external_dataset, remove_stale_qr_files,
};
use crate::services::{BlobV1, ClipboardV1, FsV1, ImageV1, LegacyV1, NetV1, ShellIntegrationV1, TimerV1};

pub const COMMUNITY_PAGE: &str = "community";
pub const CONTRIBUTORS_PAGE: &str = "contributors";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ListStatus {
    #[default]
    Idle,
    Loading,
    Ready,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageStatus {
    Loading,
    Ready { cached_at: Option<u64> },
    Failed,
    TooLarge,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    OpenFailed,
    CopyFailed,
    ImageCopyFailed,
    DatasetTooLarge,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToastItem {
    pub id: String,
    pub image: bool,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct About {
    pub cache: Option<CommunityCache>,
    pub legacy_imported: bool,
    #[serde(skip)]
    pub list_status: ListStatus,
    #[serde(skip)]
    pub live_source: Option<CommunitySource>,
    #[serde(skip)]
    pub live_groups: Option<Vec<CommunityGroup>>,
    #[serde(skip)]
    pub viewing: Option<String>,
    #[serde(skip)]
    pub notice: Option<Notice>,
    #[serde(skip)]
    pub toast: Option<ToastItem>,
    #[serde(skip)]
    toast_seq: u64,
    #[serde(skip)]
    list_seq: u64,
    #[serde(skip)]
    image_states: BTreeMap<String, ImageStatus>,
    #[serde(skip)]
    image_in_flight: BTreeSet<String>,
    #[serde(skip)]
    pub filter: FilterKind,
    #[serde(skip)]
    pub query: String,
    #[serde(skip)]
    pub filtered: FilteredContributors,
    #[serde(skip)]
    dataset_override: Option<ContributorsDataset>,
    #[serde(skip)]
    filter_seq: u64,
    #[serde(skip)]
    contributors_surface: Option<Surface>,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    Refresh,
    ReloadImage(String),
    Zoom(String),
    CloseZoom,
    StepZoom(i32),
    CopyNumber(String),
    CopyImage(String),
    OpenUrl(String),
    Search,
    ClearSearch,
    Filter,
    ResetFilter,
    ToastGone,
    #[serde(skip)]
    ListLoaded(u64, Option<FetchedList>),
    #[serde(skip)]
    ImageLoaded(u64, String, Option<String>, Result<ImageKind, ImageError>),
    #[serde(skip)]
    CopiedNumber(Result<(), Failure>),
    #[serde(skip)]
    CopiedImage(Result<(), Failure>),
    #[serde(skip)]
    OpenedUrl(Result<(), Failure>),
    #[serde(skip)]
    LegacyImported(Result<Option<LegacyCommunityCopy>, Failure>),
    #[serde(skip)]
    DatasetLoaded(ExternalDataset),
    #[serde(skip)]
    Filtered(u64, FilteredContributors),
}

impl About {
    pub fn active_dataset(&self) -> &ContributorsDataset {
        match &self.dataset_override {
            Some(dataset) => dataset,
            None => bundled_dataset(),
        }
    }

    pub fn active_groups(&self) -> &[CommunityGroup] {
        if let Some(live) = &self.live_groups {
            live
        } else if let Some(cache) = &self.cache {
            &cache.groups
        } else {
            &[]
        }
    }

    pub fn offline_saved_at(&self) -> Option<u64> {
        if self.live_groups.is_none() {
            self.cache.as_ref().filter(|c| !c.groups.is_empty()).map(|c| c.saved_at)
        } else {
            None
        }
    }

    pub fn to_local_ms(&self, utc_ms: u64, env: &Env) -> u64 {
        let now_utc = env.now_ms();
        let now_local = env.local_ms();
        if now_local >= now_utc {
            utc_ms.saturating_add(now_local - now_utc)
        } else {
            utc_ms.saturating_sub(now_utc - now_local)
        }
    }

    pub fn image_status(&self, file: &str, group: &CommunityGroup) -> ImageStatus {
        if let Some(status) = self.image_states.get(file) {
            return *status;
        }
        if let Some(cached) = self.cache.as_ref().and_then(|cache| cache.image_for(group)) {
            return ImageStatus::Ready { cached_at: Some(cached.saved_at) };
        }
        if self.image_in_flight.contains(file) {
            ImageStatus::Loading
        } else {
            ImageStatus::Failed
        }
    }

    fn recompute_contributors(&mut self, cx: &mut Cx<Act>) {
        self.filter_seq += 1;
        let dataset = self.active_dataset();
        if dataset.total_people() <= PACED_THRESHOLD {
            self.filtered = filter_contributors(dataset, self.filter, &self.query);
            self.notify_rows(cx);
            return;
        }
        let seq = self.filter_seq;
        let dataset = dataset.clone();
        let filter = self.filter;
        let query = self.query.clone();
        let timer = cx.service::<TimerV1>();
        cx.run(
            async move { filter_contributors_paced(&dataset, filter, &query, timer).await },
            move |filtered| Act::Filtered(seq, filtered),
        );
    }

    fn notify_rows(&self, cx: &mut Cx<Act>) {
        if let Some(surface) = &self.contributors_surface {
            cx.rows_changed(surface, page::CONTRIBUTORS_LIST);
        }
    }

    fn refresh_community(&mut self, cx: &mut Cx<Act>) {
        self.list_seq += 1;
        let seq = self.list_seq;
        self.list_status = ListStatus::Loading;
        self.notice = None;
        let net = cx.service::<NetV1>();
        cx.run(fetch_community_list(net), move |found| Act::ListLoaded(seq, found));
    }

    fn fetch_images_for_live(&mut self, source: CommunitySource, cx: &mut Cx<Act>) {
        let local_ms = cx.local_ms();
        let groups: Vec<(String, Option<String>)> = self
            .live_groups
            .as_deref()
            .unwrap_or(&[])
            .iter()
            .filter(|g| !is_expired(g, local_ms))
            .filter_map(|g| g.qr.as_ref().map(|file| (file.clone(), g.expires_at.clone())))
            .collect();

        let mut seen = BTreeSet::new();
        for (file, expires_at) in groups {
            if !seen.insert(file.clone()) {
                continue;
            }
            self.start_image_fetch(file, expires_at, source, cx);
        }
    }

    fn start_image_fetch(
        &mut self,
        file: String,
        expires_at: Option<String>,
        source: CommunitySource,
        cx: &mut Cx<Act>,
    ) {
        if !self.image_in_flight.insert(file.clone()) {
            return;
        }
        if !matches!(self.image_states.get(&file), Some(ImageStatus::Ready { .. })) {
            self.image_states.insert(file.clone(), ImageStatus::Loading);
        }
        let seq = self.list_seq;
        let net = cx.service::<NetV1>();
        let fs = cx.service::<FsV1>();
        let file_for_act = file.clone();
        cx.run(fetch_qr_image(net, fs, file, source), move |res| {
            Act::ImageLoaded(seq, file_for_act, expires_at, res)
        });
    }

    fn handle_list_loaded(&mut self, seq: u64, found: Option<FetchedList>, cx: &mut Cx<Act>) {
        if seq != self.list_seq {
            return;
        }
        self.image_in_flight.clear();
        match found {
            Some(FetchedList { source, groups }) => {
                let now_ms = cx.now_ms();
                let removed = match &mut self.cache {
                    Some(cache) => cache.update_groups(groups.clone(), now_ms),
                    None => {
                        self.cache = Some(CommunityCache {
                            saved_at: now_ms,
                            groups: groups.clone(),
                            images: BTreeMap::new(),
                        });
                        Vec::new()
                    }
                };
                if !removed.is_empty() {
                    let fs = cx.service::<FsV1>();
                    cx.send(remove_stale_qr_files(fs, removed));
                }
                self.live_source = Some(source);
                self.live_groups = Some(groups);
                self.list_status = ListStatus::Ready;
                self.image_states.clear();
                self.fetch_images_for_live(source, cx);
            }
            None => {
                self.live_source = None;
                self.live_groups = None;
                self.image_states.clear();
                if self.cache.as_ref().is_some_and(|c| !c.groups.is_empty()) {
                    self.list_status = ListStatus::Ready;
                } else {
                    self.list_status = ListStatus::Failed;
                }
            }
        }
    }

    fn handle_image_loaded(
        &mut self,
        seq: u64,
        file: String,
        expires_at: Option<String>,
        result: Result<ImageKind, ImageError>,
        cx: &mut Cx<Act>,
    ) {
        self.image_in_flight.remove(&file);
        if seq != self.list_seq {
            return;
        }
        match result {
            Ok(kind) => {
                let now_ms = cx.now_ms();
                if let Some(group) = self
                    .active_groups()
                    .iter()
                    .find(|g| g.qr.as_deref() == Some(file.as_str()) && g.expires_at == expires_at)
                    .cloned()
                    && let Some(cache) = &mut self.cache
                {
                    cache.put_image(&group, now_ms, kind);
                }
                self.image_states.insert(file, ImageStatus::Ready { cached_at: None });
            }
            Err(ImageError::TooLarge) => {
                self.image_states.insert(file, ImageStatus::TooLarge);
            }
            Err(ImageError::Failed) => {
                let cached = self
                    .active_groups()
                    .iter()
                    .find(|g| g.qr.as_deref() == Some(file.as_str()) && g.expires_at == expires_at)
                    .and_then(|g| self.cache.as_ref().and_then(|c| c.image_for(g)))
                    .map(|img| img.saved_at);
                let state = match cached {
                    Some(at) => ImageStatus::Ready { cached_at: Some(at) },
                    None => ImageStatus::Failed,
                };
                self.image_states.insert(file, state);
            }
        }
    }

    fn reload_image(&mut self, group_id: &str, cx: &mut Cx<Act>) {
        if self.live_groups.is_none() {
            self.refresh_community(cx);
            return;
        }
        let Some(source) = self.live_source else {
            self.refresh_community(cx);
            return;
        };
        let Some((file, expires_at)) = self
            .active_groups()
            .iter()
            .find(|g| g.id == group_id)
            .and_then(|g| g.qr.clone().map(|file| (file, g.expires_at.clone())))
        else {
            return;
        };
        self.image_states.remove(&file);
        self.start_image_fetch(file, expires_at, source, cx);
    }

    fn step_zoom(&mut self, delta: i32, cx: &Cx<Act>) {
        let Some(current) = self.viewing.as_deref() else {
            return;
        };
        let groups = groups_for_locale(self.active_groups(), cx.locale());
        let zoomable: Vec<&CommunityGroup> = groups
            .into_iter()
            .filter(|g| g.qr.is_some() && !is_expired(g, cx.local_ms()))
            .collect();
        let Some(pos) = zoomable.iter().position(|g| g.id == current) else {
            self.viewing = None;
            return;
        };
        let next = (pos as i32 + delta).clamp(0, zoomable.len().saturating_sub(1) as i32) as usize;
        if let Some(target) = zoomable.get(next) {
            self.viewing = Some(target.id.clone());
        }
    }

    fn copy_image(&mut self, group_id: &str, cx: &mut Cx<Act>) {
        let Some(group) = self.active_groups().iter().find(|g| g.id == group_id).cloned() else {
            self.notice = Some(Notice::ImageCopyFailed);
            return;
        };
        let Some(file) = group.qr.clone() else {
            self.notice = Some(Notice::ImageCopyFailed);
            return;
        };
        let kind = self
            .cache
            .as_ref()
            .and_then(|c| c.image_for(&group))
            .map(|c| c.kind)
            .unwrap_or(ImageKind::Png);
        self.notice = None;
        let fs = cx.service::<FsV1>();
        let image = cx.service::<ImageV1>();
        let blob_svc = cx.service::<BlobV1>();
        let clipboard = cx.service::<ClipboardV1>();
        let data_dir = cx.data_dir().to_owned();
        cx.run(
            copy_qr_image(fs, image, blob_svc, clipboard, file, kind, data_dir),
            Act::CopiedImage,
        );
    }

    fn show_toast(&mut self, image: bool) {
        self.toast_seq += 1;
        self.toast = Some(ToastItem {
            id: format!("about-toast-{}", self.toast_seq),
            image,
        });
    }
}

impl Plugin for About {
    type Act = Act;

    const TEXT: Texts = Texts {
        zh: include_str!("../text/zh.toml"),
        en: include_str!("../text/en.toml"),
    };

    fn start(&mut self, cx: &mut Cx<Act>) {
        self.filtered = filter_contributors(self.active_dataset(), self.filter, &self.query);
        if !self.legacy_imported {
            let legacy = cx.service::<LegacyV1>();
            let fs = cx.service::<FsV1>();
            cx.run(import_legacy_copy(legacy, fs), Act::LegacyImported);
        }
        let fs = cx.service::<FsV1>();
        cx.run(load_external_dataset(fs), Act::DatasetLoaded);
    }

    fn visible(&mut self, surface: &Surface, visible: bool, cx: &mut Cx<Act>) {
        if surface.point != Point::Settings {
            return;
        }
        match surface.id.as_str() {
            COMMUNITY_PAGE => {
                if visible {
                    self.notice = None;
                    if matches!(self.list_status, ListStatus::Idle | ListStatus::Failed) {
                        self.refresh_community(cx);
                    }
                } else {
                    self.viewing = None;
                    self.notice = None;
                    self.toast = None;
                }
            }
            CONTRIBUTORS_PAGE => {
                if visible {
                    self.contributors_surface = Some(surface.clone());
                    if self.notice != Some(Notice::DatasetTooLarge) {
                        self.notice = None;
                    }
                } else {
                    self.contributors_surface = None;
                    if self.notice != Some(Notice::DatasetTooLarge) {
                        self.notice = None;
                    }
                    self.toast = None;
                }
            }
            _ => {}
        }
    }

    fn command(&mut self, command: &str, cx: &mut Cx<Act>) {
        if command == "refresh" {
            self.refresh_community(cx);
        }
    }

    fn view(&self, surface: &Surface, env: &Env) -> Node {
        if surface.id == CONTRIBUTORS_PAGE {
            page::contributors(self, env)
        } else {
            page::community(self, env)
        }
    }

    fn rows(&self, request: fuyu_plugin::RowsRequest<'_>) -> Vec<Row> {
        let fuyu_plugin::RowsRequest { list, from, to, env, .. } = request;
        if list == page::CONTRIBUTORS_LIST {
            page::contributor_rows(self, env, from, to)
        } else {
            Vec::new()
        }
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Refresh => self.refresh_community(cx),
            Act::ReloadImage(group_id) => self.reload_image(&group_id, cx),
            Act::Zoom(group_id) => {
                self.notice = None;
                self.viewing = Some(group_id);
            }
            Act::CloseZoom => {
                self.viewing = None;
                self.notice = None;
            }
            Act::StepZoom(delta) => self.step_zoom(delta, cx),
            Act::CopyNumber(number) => {
                self.notice = None;
                let clipboard = cx.service::<ClipboardV1>();
                let req = Write::new(ClipContent::text(number)).with_unrecorded(false);
                cx.run(async move { clipboard.write(Caller::default(), req).await }, Act::CopiedNumber);
            }
            Act::CopyImage(group_id) => self.copy_image(&group_id, cx),
            Act::OpenUrl(url) => {
                if let Some(safe) = parse_https_url(&url) {
                    self.notice = None;
                    let shell = cx.service::<ShellIntegrationV1>();
                    cx.run(async move { shell.open(Caller::default(), Open::new(safe)).await }, Act::OpenedUrl);
                } else {
                    self.notice = Some(Notice::OpenFailed);
                }
            }
            Act::Search => {
                let next: String = cx.value().unwrap_or_default();
                if next != self.query {
                    self.query = next;
                    self.recompute_contributors(cx);
                }
            }
            Act::ClearSearch => {
                self.query.clear();
                if let Some(surface) = cx.surface().cloned().or_else(|| self.contributors_surface.clone()) {
                    cx.edit(&surface, page::SEARCH_INPUT, Edit::Clear);
                }
                self.recompute_contributors(cx);
            }
            Act::Filter => {
                let picked: Vec<String> = cx.value().unwrap_or_default();
                let next = picked.first().map(|id| FilterKind::from_id(id)).unwrap_or(FilterKind::All);
                if next != self.filter {
                    self.filter = next;
                    self.recompute_contributors(cx);
                }
            }
            Act::ResetFilter => {
                self.filter = FilterKind::All;
                self.query.clear();
                if let Some(surface) = cx.surface().cloned().or_else(|| self.contributors_surface.clone()) {
                    cx.edit(&surface, page::SEARCH_INPUT, Edit::Clear);
                }
                self.recompute_contributors(cx);
            }
            Act::ToastGone => {
                let gone: String = cx.value().unwrap_or_default();
                if self.toast.as_ref().is_some_and(|item| item.id == gone) {
                    self.toast = None;
                }
            }
            Act::ListLoaded(seq, found) => self.handle_list_loaded(seq, found, cx),
            Act::ImageLoaded(seq, file, expires_at, res) => {
                self.handle_image_loaded(seq, file, expires_at, res, cx);
            }
            Act::CopiedNumber(Ok(())) => self.show_toast(false),
            Act::CopiedNumber(Err(_)) => self.notice = Some(Notice::CopyFailed),
            Act::CopiedImage(Ok(())) => self.show_toast(true),
            Act::CopiedImage(Err(_)) => self.notice = Some(Notice::ImageCopyFailed),
            Act::OpenedUrl(Ok(())) => {}
            Act::OpenedUrl(Err(_)) => self.notice = Some(Notice::OpenFailed),
            Act::LegacyImported(Ok(Some(copy))) => {
                self.legacy_imported = true;
                if self.cache.is_none() {
                    let has_groups = !copy.cache.groups.is_empty();
                    self.cache = Some(copy.cache);
                    if has_groups && self.list_status == ListStatus::Failed {
                        self.list_status = ListStatus::Ready;
                    }
                }
            }
            Act::LegacyImported(Ok(None)) => {
                self.legacy_imported = true;
            }
            Act::LegacyImported(Err(_)) => {}
            Act::DatasetLoaded(ExternalDataset::Loaded(dataset)) => {
                self.dataset_override = Some(*dataset);
                self.recompute_contributors(cx);
            }
            Act::DatasetLoaded(ExternalDataset::TooLarge) => {
                self.notice = Some(Notice::DatasetTooLarge);
            }
            Act::DatasetLoaded(ExternalDataset::Missing) => {}
            Act::Filtered(seq, filtered) => {
                if seq == self.filter_seq {
                    self.filtered = filtered;
                    self.notify_rows(cx);
                }
            }
        }
    }

    fn stop(&mut self, _cx: &mut Cx<Act>) {
        self.viewing = None;
        self.notice = None;
        self.toast = None;
        self.image_in_flight.clear();
    }
}

export!(About);
