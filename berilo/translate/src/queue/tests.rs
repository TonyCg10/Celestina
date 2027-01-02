//! The translator's queue: its bounds, its order, and what a view gone wrong costs.

use super::*;
use crate::Lang;

type Checked = Result<(), &'static str>;

fn route(from: &str, to: &str) -> Result<Route, &'static str> {
    let lang = |code| Lang::of(code).ok_or("no language");
    Route::between(lang(from)?, lang(to)?).ok_or("no route")
}

fn batch(texts: &[&str]) -> Batch {
    let blocks = texts.iter().zip(10..).map(|(text, id)| Block {
        id,
        text: (*text).to_owned(),
    });
    Batch {
        blocks: blocks.collect(),
        markup: false,
    }
}

fn block(batch: BatchId, block: u32, text: Option<&str>) -> Told {
    Told::Block {
        batch,
        block,
        text: text.map(str::to_owned),
    }
}

fn whole(batch: BatchId) -> Told {
    Told::Ended {
        batch,
        result: Ok(()),
    }
}

#[test]
fn blocks_go_one_at_a_time_in_their_order() -> Checked {
    let mut q = Queue::default();
    let (a, _) = q.push(route("en", "es")?, batch(&["one", "two"]));
    let (b, _) = q.push(route("fr", "es")?, batch(&["trois"]));
    assert_eq!(q.route(), Some(route("en", "es")?));
    let first = q.ask_next().ok_or("nothing to ask")?;
    assert_eq!((first.text.as_str(), q.ask_next()), ("one", None));
    let told = q.said(first.turn, "uno".to_owned());
    assert_eq!(told, Ok(vec![block(a, 10, Some("uno"))]));
    let second = q.ask_next().ok_or("nothing to ask")?;
    let told = q.said(second.turn, "dos".to_owned());
    assert_eq!(told, Ok(vec![block(a, 11, Some("dos")), whole(a)]));
    assert_eq!(q.route(), Some(route("fr", "es")?));
    let third = q.ask_next().ok_or("nothing to ask")?;
    let told = q.said(third.turn, "tres".to_owned());
    assert_eq!(told, Ok(vec![block(b, 10, Some("tres")), whole(b)]));
    assert_eq!((q.route(), q.ask_next()), (None, None));
    Ok(())
}

#[test]
fn too_much_text_is_refused_whole() -> Checked {
    let long = "a".repeat(BLOCK_MAX);
    let many = vec!["a"; BLOCKS_MAX + 1];
    let heavy = vec![long.as_str(); BATCH_MAX / BLOCK_MAX + 1];
    let mut q = Queue::default();
    for texts in [vec![format!("{long}a").as_str()], many, heavy] {
        let (id, told) = q.push(route("en", "es")?, batch(&texts));
        assert_eq!(told, Some(ended(id, Failure::TooMuch)));
    }
    assert_eq!(q.route(), None);
    for _ in 0..WAITING_MAX {
        assert_eq!(q.push(route("en", "es")?, batch(&[&long])).1, None);
    }
    let (id, told) = q.push(route("en", "es")?, batch(&["a"]));
    assert_eq!(told, Some(ended(id, Failure::TooMuch)));
    let (id, told) = Queue::default().push(route("en", "es")?, batch(&[]));
    assert_eq!(told, Some(whole(id)));
    Ok(())
}

#[test]
fn an_answer_that_is_no_translation_is_not_kept() -> Checked {
    for (turn, text) in [
        (0, "uno".to_owned()),
        (2, "uno".to_owned()),
        (1, "a".repeat(3 * GROWTH + GROWTH_FLOOR + 1)),
        (1, "u\0no".to_owned()),
        (1, "u\u{1b}no".to_owned()),
    ] {
        let mut q = Queue::default();
        let (id, _) = q.push(route("en", "es")?, batch(&["one"]));
        assert_eq!(q.said(1, "early".to_owned()), Err(Distrusted));
        q.ask_next();
        assert_eq!(q.said(turn, text), Err(Distrusted));
        assert_eq!(q.lost(), [block(id, 10, None), whole(id)]);
    }
    assert!(believable("a\u{b}b", "a\u{b}\n\tb"));
    Ok(())
}

#[test]
fn a_view_that_dies_costs_its_block_and_a_few_end_the_batch() -> Checked {
    let mut q = Queue::default();
    let (a, _) = q.push(route("en", "es")?, batch(&["1", "2", "3", "4"]));
    let (b, _) = q.push(route("en", "es")?, batch(&["5"]));
    for n in 10..12 {
        q.ask_next();
        assert_eq!(q.lost(), [block(a, n, None)]);
    }
    // One that never opened had no block.
    assert_eq!(q.lost(), [ended(a, Failure::Translator)]);
    let ask = q.ask_next().ok_or("the other batch does not go on")?;
    assert_eq!(ask.text, "5");
    assert_eq!(q.end_all(), [ended(b, Failure::Translator)]);
    assert!(!q.at_work());
    Ok(())
}

#[test]
fn a_stopped_batch_says_nothing_more() -> Checked {
    let mut q = Queue::default();
    let (a, _) = q.push(route("en", "es")?, batch(&["one", "two"]));
    let (b, _) = q.push(route("en", "es")?, batch(&["three"]));
    let ask = q.ask_next().ok_or("nothing to ask")?;
    q.stop(a);
    assert!(
        q.at_work() && q.ask_next().is_none(),
        "the view is still at it"
    );
    assert_eq!(q.said(ask.turn, "uno".to_owned()), Ok(Vec::new()));
    assert_eq!(q.ask_next().map(|a| a.text).as_deref(), Some("three"));
    q.stop(b);
    assert!(q.lost().is_empty());
    Ok(())
}

#[test]
fn a_model_that_is_not_there_ends_what_needs_it() -> Checked {
    let mut q = Queue::default();
    let (a, _) = q.push(route("fr", "es")?, batch(&["un"]));
    let (b, _) = q.push(route("en", "es")?, batch(&["one"]));
    q.push(route("fr", "en")?, batch(&["deux"]));
    let model = route("en", "es")?.models().next().ok_or("no model")?;
    let gone = [ended(a, Failure::NoModel), ended(b, Failure::NoModel)];
    assert_eq!(q.no_model(model), gone);
    assert_eq!(q.route(), Some(route("fr", "en")?));
    Ok(())
}
