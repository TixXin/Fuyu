use std::sync::Arc;

use fuyu_api::{
    BoxFuture, Failure, Inbound, Manifest, Setting, SettingKind, SettingsOptions, SettingsQuery,
};

use crate::{
    Kernel, Package, Status, lock, shared::UnitHandle,
    unit::{BoundOptions, OptionCaller, OptionRequest, Question},
};

impl Kernel {
    pub fn settings_options(
        &self,
        plugin: impl Into<String>,
        query: SettingsQuery,
    ) -> BoxFuture<'static, Result<SettingsOptions, Failure>> {
        let plugin = plugin.into();
        let manifest = lock(&self.0.book).packages.get(plugin.as_str()).map(|p| Arc::clone(&p.manifest));
        match manifest {
            Some(manifest) => self.settings_options_for(manifest, query),
            None => Box::pin(async { Err(Failure::new(Failure::NOT_FOUND, "plugin not found")) }),
        }
    }

    pub fn settings_options_for(
        &self,
        manifest: Arc<Manifest>,
        query: SettingsQuery,
    ) -> BoxFuture<'static, Result<SettingsOptions, Failure>> {
        self.ask_settings_options(manifest, query, OptionCaller::Direct)
    }

    pub fn load_settings_options(
        &self,
        manifest: Arc<Manifest>,
        query: SettingsQuery,
    ) -> BoxFuture<'static, Result<SettingsOptions, Failure>> {
        self.ask_settings_options(manifest, query, OptionCaller::Loader)
    }

    fn ask_settings_options(
        &self,
        manifest: Arc<Manifest>,
        query: SettingsQuery,
        caller: OptionCaller,
    ) -> BoxFuture<'static, Result<SettingsOptions, Failure>> {
        let kernel = Kernel(Arc::clone(&self.0));
        Box::pin(async move {
            let (package, unit) = kernel.options_target(&manifest)?;
            check_query(&package.manifest.settings, &query)?;
            let request = Arc::new(BoundOptions::new(&unit, OptionRequest { package, query, caller }));
            request.check_committed(&unit)?;
            drop(unit);
            let question = Question::SettingsOptions(request.clone());
            let answer = kernel.question(&manifest.id, question).await;
            let (current, recipient) = kernel.options_target(&manifest)?;
            request.check_target(&current, &recipient)?;
            let answer = answer.map_err(|failure| {
                if failure.is(Failure::NOT_READY) && failure.message == Inbound::SETTINGS_SERVICE {
                    Failure::new(Failure::UNSUPPORTED, "settings.options")
                } else {
                    failure
                }
            })?;
            let options = read_options(&request.query.key, &answer)?;
            request.check_committed(&recipient)?;
            Ok(options)
        })
    }

    fn options_target(&self, manifest: &Arc<Manifest>) -> Result<(Arc<Package>, UnitHandle), Failure> {
        let book = lock(&self.0.book);
        let plugin = manifest.id.as_str();
        let package = book.packages.get(plugin)
            .filter(|p| Arc::ptr_eq(&p.manifest, manifest))
            .ok_or_else(|| Failure::new(Failure::PEER_GONE, "the plugin was replaced"))?;
        let unit = book.units.get(plugin).filter(|unit| {
            book.roster.on(plugin) && !unit.tx.is_closed()
                && matches!(*lock(&unit.status), Status::Running | Status::Idle | Status::Starting)
        }).ok_or_else(|| Failure::new(Failure::NOT_READY, "plugin not available"))?;
        if package.code.is_none() {
            return Err(Failure::new(Failure::UNSUPPORTED, "settings.options"));
        }
        Ok((Arc::clone(package), unit.clone()))
    }
}

fn check_query(settings: &[Setting], query: &SettingsQuery) -> Result<(), Failure> {
    let invalid = || Failure::new(Failure::BAD_PARAMS, "invalid settings query");
    let field = settings.iter().find(|s| s.key == query.key)
        .ok_or_else(|| Failure::new(Failure::NOT_FOUND, "setting not found"))?;
    let details = field.details().map_err(|_| invalid())?;
    let invalid_name = |s: &str| s.is_empty() || s.contains(|c: char| c.is_whitespace() || c.is_control());
    if invalid_name(&query.key)
        || !matches!(field.kind, SettingKind::Choice | SettingKind::Select | SettingKind::Multi)
        || invalid_name(&details.options_from)
        || details.options_from != query.options_from
        || !field.condition_problems(settings).is_empty()
        || details.depends_on.len() != query.values.len()
        || !query.query.is_empty() && !details.searchable
        || query.query.chars().count() > 200
        || query.query.contains(char::is_control)
    {
        return Err(invalid());
    }
    for (key, value) in &query.values {
        if invalid_name(key) || !details.depends_on.contains(key) {
            return Err(invalid());
        }
        let source = settings.iter().find(|s| s.key == *key).ok_or_else(invalid)?;
        if matches!(source.kind, SettingKind::Password | SettingKind::Unknown)
            || source.extra.contains_key("secret_id")
            || !(source.accepts(value) || value.is_null() && source.default.is_null())
        {
            return Err(invalid());
        }
    }
    Ok(())
}

fn read_options(key: &str, bytes: &[u8]) -> Result<SettingsOptions, Failure> {
    let answer: SettingsOptions = serde_json::from_slice(bytes)
        .map_err(|_| Failure::new(Failure::BAD_RESULT, "invalid settings options"))?;
    if answer.key != key {
        return Err(Failure::new(Failure::BAD_RESULT, "wrong settings key"));
    }
    Setting::check_options(&answer.items).map_err(|why| Failure::new(Failure::BAD_RESULT, why))?;
    Ok(answer)
}

#[cfg(test)]
mod tests;
