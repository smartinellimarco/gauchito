use super::*;

struct Example {
    place: String,
    code: String,
}

fn docs() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs")
}

fn pages(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();

    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();

        if path.is_dir() {
            found.extend(pages(&path));
        } else if path.extension().is_some_and(|e| e == "md") {
            found.push(path);
        }
    }

    found.sort();

    found
}

fn checked(page: &Path) -> Vec<Example> {
    let text = std::fs::read_to_string(page).unwrap();
    let mut examples = Vec::new();
    let mut open: Option<Example> = None;

    for (n, line) in text.lines().enumerate() {
        if let Some(example) = open.as_mut() {
            if line == "```" {
                examples.extend(open.take());
            } else {
                example.code.push_str(line);
                example.code.push('\n');
            }
        } else if line == "```lua check" {
            open = Some(Example { place: format!("{}:{}", page.display(), n + 1), code: String::new() });
        }
    }

    examples
}

fn tutorial() -> String {
    let text = std::fs::read_to_string(docs().join("tutorial.md")).unwrap();
    let (_, whole) = text.split_once("## The whole file").unwrap();
    let (_, code) = whole.split_once("```lua\n").unwrap();
    let (code, _) = code.split_once("```").unwrap();

    code.to_string()
}

fn ctrl(c: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(c), Modifiers::CONTROL)
}

#[test]
fn every_checked_example_of_the_concepts_runs() {
    let examples: Vec<Example> = pages(&docs().join("concepts")).iter().flat_map(|page| checked(page)).collect();

    assert!(!examples.is_empty());

    for example in examples {
        run(async {
            let (rt, _keys) = runtime(vec![]);

            boot(&rt, &format!("return function()\n{}end", example.code)).unwrap();
            until_done(&rt).await;
            assert_eq!(rt.error(), None, "{}", example.place);
        })
    }
}

#[test]
fn the_tutorial_types_saves_and_quits() {
    run(async {
        let path = scratch_dir("tutorial").join("notes.txt");
        let (rt, keys) = runtime(vec![path.display().to_string()]);

        boot(&rt, &tutorial()).unwrap();

        for key in [key('h'), key('ñ'), KeyEvent::new(KeyCode::Left, Modifiers::NONE), key('i')] {
            keys.send(key).unwrap();
        }

        keys.send(ctrl('s')).unwrap();
        keys.send(ctrl('q')).unwrap();
        until_done(&rt).await;
        assert_eq!(rt.error(), None);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "hiñ");
    })
}

#[test]
fn every_checked_recipe_loads_into_the_tutorial() {
    let tutorial = tutorial();
    let (top, main) = tutorial.split_once("return function()").unwrap();
    let examples: Vec<Example> = pages(&docs().join("recipes")).iter().flat_map(|page| checked(page)).collect();

    assert!(!examples.is_empty());

    for example in examples {
        let (rt, _keys) = runtime(vec![]);
        let source = format!("{top}{}return function(){main}", example.code);

        assert!(rt.load(&source).is_ok(), "{}: {:?}", example.place, rt.load(&source).err());
    }
}
