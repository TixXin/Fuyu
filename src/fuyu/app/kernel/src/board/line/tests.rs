use fuyu_api::{Outbound, raw, view::{Line, Span}};

use super::*;
use crate::fake::{World, plain};

const ID: &str = "@sample/lines";
const POINTS: &str = r#"points = [
    { kind = "island.line/v2", id = "job", title = { zh = "进度", en = "Progress" } },
]"#;

fn post() -> Outbound {
    let surface = Surface::new(Point::Line, "job");
    let line = Line::new().with_spans(vec![Span::new("八秒")]).with_ttl_ms(8000);
    Outbound::Put { surface, content: raw(&line).unwrap() }
}

#[tokio::test(start_paused = true)]
async fn unread_closes_are_bounded_without_holding_content_or_blocking_publications() {
    let world = World::new();
    world.fakes.script("a", || plain(&[], |message, out| {
        if matches!(message, Inbound::Start(_)) {
            out.said.push(post());
        }
        Ok(())
    }));
    world.install(ID, "a", POINTS).await;
    world.up(ID).await;
    let k = &world.kernel;
    let board = &k.0.board;
    let row = k.placed(Point::Line).pop().unwrap();
    let key = (row.plugin.clone(), row.surface.clone());
    let number = lock(&board.0).all[&key].run;
    let run = Arc::downgrade(&lock(&k.0.launched)[ID]);
    let tx = lock(&k.0.book).units[ID].tx.downgrade();
    let original = Arc::downgrade(&row.content);
    drop(row.content);
    assert!(k.close_line(ID, row.surface, row.revision, Closed::Expired));
    assert!(original.upgrade().is_none());
    let expire = |index: usize| {
        let publisher = LinePublisher { run: run.clone(), tx: tx.clone() };
        let Outbound::Put { surface, content } = post() else { unreachable!() };
        let at = surface.with_instance(Some(index.to_string()));
        board.put_line(&row.plugin, &at, content.into(), number, false, Some(Box::new(publisher))).unwrap();
        let revision = k.placed(Point::Line)[0].revision;
        k.close_line(ID, at, revision, Closed::Expired)
    };
    for i in 1..MAX_PENDING {
        assert!(expire(i));
    }
    assert!(!expire(MAX_PENDING));
    assert!(k.placed(Point::Line).is_empty() && !board.holds(ID));
    assert_eq!(world.heard(ID, "\"closed\""), 0);
    world.until(|w| w.heard(ID, "\"closed\"") == MAX_PENDING).await;
    assert!(lock(&board.0).lines.pending.is_empty());
    assert!(expire(MAX_PENDING));
    world.until(|w| w.heard(ID, "\"closed\"") == MAX_PENDING + 1).await;
    assert!(lock(&board.0).lines.pending.is_empty());
    k.close().await;
}
