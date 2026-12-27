use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Surface, Texts, api::Caller, view};
use fuyu_system_integration::dialog::{Dialog, DialogV1, OpenFiles, SaveFile};
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
struct Sample {
    #[serde(skip)]
    status: String,
}

#[derive(Serialize, Deserialize)]
enum Act {
    Files,
    Folder,
    Save,
    Answer(Result<Option<usize>, Failure>),
}

impl Plugin for Sample {
    type Act = Act;
    const TEXT: Texts = Texts {
        zh: include_str!("../text/zh.toml"),
        en: include_str!("../text/en.toml"),
    };

    fn view(&self, _: &Surface, env: &Env) -> Node {
        let mut rows = vec![
            Node::from(view::button(env.t("files")).on(Act::Files)),
            view::button(env.t("folder")).on(Act::Folder).into(),
            view::button(env.t("save")).on(Act::Save).into(),
        ];
        if !self.status.is_empty() {
            rows.push(view::text(&self.status).into());
        }
        view::column(rows).into()
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        let dialog = cx.client::<DialogV1>();
        let caller = Caller::default();
        match act {
            Act::Files => cx.run(async move {
                let paths = dialog.open_files(caller, OpenFiles::new().with_multiple(true)).await?;
                Ok(paths.map(|paths| paths.len()))
            }, Act::Answer),
            Act::Folder => cx.run(async move {
                let directory = dialog.open_folder(caller, ()).await?;
                Ok(directory.map(|_| 1))
            }, Act::Answer),
            Act::Save => {
                let request = SaveFile::new(cx.t("suggested"));
                cx.run(async move {
                    let destination = dialog.save_file(caller, request).await?;
                    Ok(destination.map(|_| 1))
                }, Act::Answer);
            }
            Act::Answer(result) => {
                self.status = match result {
                    Ok(Some(count)) => cx.tf("selected", &[("count", &count)]),
                    Ok(None) => cx.t("cancelled").to_owned(),
                    Err(error) if error.is("busy") => cx.t("busy").to_owned(),
                    Err(_) => cx.t("failed").to_owned(),
                };
            }
        }
    }
}

fuyu_plugin::export!(Sample);

#[cfg(test)]
mod tests;
