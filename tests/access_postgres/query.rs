//! Exercise an application-defined route through the guarded task host.
use super::*;

fn add_preview(project: &Path) {
    let manifest = project.join("aiv.toml");
    let config = fs::read_to_string(&manifest)
        .unwrap()
        // The Erlang generator escapes this reserved name. HTTP must use
        // the same target as calls between application modules.
        .replace(
            r#""main", "estimate""#,
            r#""main", "estimate", "module_info""#,
        )
        .replace("[web.post]", "[web.post]\npreview = \"task.module_info\"");
    fs::write(manifest, config).unwrap();
    let append = |file: &str, text: &str| {
        let mut f = OpenOptions::new()
            .append(true)
            .open(project.join(file))
            .unwrap();
        writeln!(f, "\n{text}").unwrap();
    };
    append(
        "src/domain.aivl",
        "pub type Stage { InProgress Finished }
pub type Step { Step(stage: Stage, note: Result(String, Nil)) }
pub type Preview { Preview(ticks: Int, steps: List(Result(Step, Nil))) }
pub type PreviewResult { PreviewResult(status: Status, steps: List(Result(Step, Nil))) }",
    );
    // A finite tail call keeps the timeout probe independent of heap exhaustion.
    append(
        "src/task.aivl",
        "module_info task:domain.Summary request:domain.Preview =
  count_down(request.ticks,domain.PreviewResult(task.status,request.steps))

count_down ticks result =
  ticks > 0 -> count_down(ticks - 1,result)
  _ -> result",
    );
}

#[test]
fn nested_query_recovers_after_timeout_and_traces_only_final_status_and_read() {
    const TITLE: &str = "stored-title-marker";
    const NOTE: &str = "nested-request-marker";
    let f = Fixture::new();
    let (project, _) = tasks_with(&f, add_preview);
    let mut host = f.start_with_trace(&project, true);
    let mut stderr = host.child.stderr.take().unwrap();
    let trace = thread::spawn(move || {
        let mut bytes = Vec::new();
        stderr.read_to_end(&mut bytes).unwrap();
        bytes
    });
    let url = &host.address;
    let create = json!({"id":"create","version":0,
        "value":{"title":TITLE,"status":"Open","effort":9,"notes":PRIVATE}});
    assert_eq!(
        request(url, &f.owner, "PUT", TASK, &create.to_string(), 200)["version"],
        1
    );

    let preview = |steps: &Value, ticks: u64, code| {
        let body = json!({"ticks":ticks,"steps":steps});
        request(
            url,
            &f.member,
            "POST",
            "/tasks/a/preview",
            &body.to_string(),
            code,
        )
    };
    for bad in [
        json!({"stage":"InProgress"}),
        json!({"stage":"in_progress","note":null}),
        json!({"stage":"Finished","note":null,"extra":true}),
    ] {
        assert_eq!(preview(&json!([bad]), 0, 400), json!({"error":"invalid"}));
    }
    let steps = json!([{"stage":"InProgress","note":NOTE},null,{"stage":"Finished","note":null}]);
    assert_eq!(
        preview(&steps, 2_000_000_000, 503),
        json!({"error":"unavailable"})
    );
    assert_eq!(
        preview(&steps, 1, 200),
        json!({"key":"a","version":1,"value":{"status":"Open","steps":steps}})
    );
    drop(host);
    let audit = output(f.cli(&project, "audit").args(["--deep", "--json"]), true);
    assert_eq!(audit["history_rows"], 1);

    let bytes = trace.join().unwrap();
    f.assert_redacted(&bytes, TITLE, NOTE);
    let mut events = serde_json::Deserializer::from_slice(&bytes).into_iter::<Value>();
    let mut expect = |kind: &str, field: &str, label: &str, status: u16| {
        let event = events.next().expect("missing trace").unwrap();
        let duration = event["duration_us"].as_u64().unwrap();
        assert_eq!(
            event,
            json!({"event":kind,(field):label,"status":status,"duration_us":duration})
        );
        duration
    };
    expect("transaction", "outcome", "commit", 200);
    expect("http", "route", "record", 200);
    for status in [400, 400, 400, 503, 200] {
        let read = expect("transaction", "outcome", "read", 200);
        let total = expect("http", "route", "query", status);
        if status == 503 {
            // Distinguish the one-second worker deadline from an immediate crash.
            assert!(total >= read + 900_000);
        }
    }
    assert!(events.next().is_none());
}
