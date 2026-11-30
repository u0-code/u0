//! u0's tools for what runs on its own: the workflows and their runs
//! (`Call::Workflows`, `Call::StartFlow`), and the scheduled tasks
//! (`Event::Tasks` as a device that may only read hears it; `SetTask`,
//! `RunTask`, `DropTask`).

use rmcp::{handler::server::wrapper::Parameters, schemars, tool, tool_router};
use serde::{Deserialize, Serialize};

use super::{Tools, said};
use crate::{
    proto::{Event, Told},
    workflows,
};

#[derive(Serialize, Deserialize, schemars::JsonSchema)]
struct StartWorkflow {
    /// The workflow, by its name as `list_workflows` gives it.
    workflow: String,
    /// What its steps are given as `{{input}}`.
    #[serde(default)]
    input: String,
}

#[derive(Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
enum Change {
    /// It runs no more on its schedule until resumed.
    Pause,
    Resume,
    /// It runs now, whatever its schedule says.
    Run,
    /// It is taken away.
    Remove,
}

#[derive(Serialize, Deserialize, schemars::JsonSchema)]
struct ChangeTask {
    /// The task, by its id as `list_tasks` gives it.
    id: u64,
    change: Change,
}

#[tool_router(router = flow_router, vis = "pub(super)")]
impl Tools {
    /// The workflows (your files in u0's `workflows` folder): each
    /// one's name, what it is for and its steps, or why its file does
    /// not read; and their runs, each one's id, input, state and the
    /// steps it has done. To one that may only read, no step's command
    /// nor what a step gave back, as a device of read scope is told them.
    #[tool]
    async fn list_workflows(&self) -> Result<String, String> {
        let flows = workflows::load(&self.shared.home);
        let runs = (self.shared.runs.lock().expect("runs").clone()).map(|r| r.runs);
        let all = Event::Workflows { flows, runs };
        let told = if self.reads_only() {
            all.for_reader(&self.shared.roots())
        } else {
            Told::As(all)
        };
        let Told::As(Event::Workflows { flows, runs }) = told else {
            return Err("The workflows could not be told".into());
        };
        let flows: Vec<_> = (flows.into_iter())
            .map(|flow| match flow {
                Ok(f) => serde_json::json!({"name": f.name, "about": f.about,
                    "agent": f.agent, "project": f.project, "steps": f.steps}),
                Err((name, why)) => serde_json::json!({"name": name, "does_not_read": why}),
            })
            .collect();
        said(&serde_json::json!({"workflows": flows, "runs": runs}))
    }

    /// Begin a run of a workflow with `input`: its id, whose state
    /// `list_workflows` gives. You are asked first.
    #[tool]
    async fn start_workflow(
        &self,
        Parameters(ask): Parameters<StartWorkflow>,
    ) -> Result<String, String> {
        self.session().ok_or(super::OUTSIDE)?;
        if !crate::settings::Settings::load(&self.shared.home)
            .0
            .workflows_enabled
        {
            return Err("Workflows are turned off in Settings › Workflows.".into());
        }
        crate::workflows::find(&self.shared.home, &ask.workflow)?;
        // What its steps are given, whole: you allow a run on it.
        let title = if ask.input.is_empty() {
            format!("Run the workflow “{}” with no input", ask.workflow)
        } else {
            format!("Run the workflow “{}” on “{}”", ask.workflow, ask.input)
        };
        self.allowed("start_workflow", title, &ask).await?;
        let run = self.shared.start_flow(ask.workflow, ask.input)?;
        Ok(format!("Run {run} began."))
    }

    /// The scheduled tasks: each one's id, title, prompt, agent, project,
    /// schedule, whether it is paused, and its last run. A webhook's
    /// address is not given.
    #[tool]
    async fn list_tasks(&self) -> Result<String, String> {
        let mut tasks = self.shared.tasks.lock().expect("tasks").clone()?.tasks;
        if self.reads_only() {
            let roots = self.shared.roots();
            tasks.retain(|t| roots.hold(&t.project));
        }
        for task in &mut tasks {
            if let crate::tasks::Schedule::Hook(hook) = &mut task.schedule {
                hook.token.clear();
            }
        }
        said(&tasks)
    }

    /// Pause a scheduled task, resume it, run it now or take it away. You
    /// are asked first.
    #[tool]
    async fn change_task(&self, Parameters(ask): Parameters<ChangeTask>) -> Result<String, String> {
        let task = (self.shared.tasks.lock().expect("tasks").as_ref())
            .map_err(Clone::clone)?
            .tasks
            .iter()
            .find(|t| t.id == ask.id)
            .cloned()
            .ok_or("No task has that id: list_tasks says which do")?;
        let doing = match ask.change {
            Change::Pause => "Pause",
            Change::Resume => "Resume",
            Change::Run => "Run",
            Change::Remove => "Remove",
        };
        let title = format!("{doing} the task “{}”", task.title);
        self.allowed("change_task", title, &ask).await?;
        match ask.change {
            Change::Pause | Change::Resume => {
                let paused = matches!(ask.change, Change::Pause);
                self.shared.set_task(crate::tasks::Task { paused, ..task });
            }
            Change::Run => self.shared.run_with(ask.id, None, str::to_owned),
            Change::Remove => self.shared.drop_task(ask.id),
        }
        Ok("Done.".into())
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use serde_json::json;

    use super::super::{
        OUTSIDE,
        tests::{Client, answer_card, in_session},
    };

    /// Your tasks: a webhook's, and one each day.
    fn tasks(home: &std::path::Path) {
        let task = |id: u64, title: &str, schedule| {
            json!({"id": id, "title": title, "prompt": "Look", "agent": "a",
                "project": home, "schedule": schedule})
        };
        let tasks = json!({"tasks": [
            task(1, "On push", json!({"hook": {"token": "s3cret-t0ken", "signed": true}})),
            task(2, "Each morning", json!({"daily": {"minute": 540, "days": []}})),
        ]});
        std::fs::write(home.join("tasks.json"), tasks.to_string()).unwrap();
    }

    #[test]
    fn the_tasks_are_listed_without_a_webhooks_address_and_changed_as_you_allow() {
        let home = tempfile::tempdir().unwrap();
        tasks(home.path());
        let (server, said, mut client) = in_session(home.path(), home.path());
        client.call("list_tasks", &json!({}));
        let (listed, _) = client.result();
        assert!(listed.contains("Each morning") && listed.contains("On push"));
        assert!(!listed.contains("s3cret-t0ken"), "{listed}");
        client.call("change_task", &json!({"id": 2, "change": "pause"}));
        let title = answer_card(&server, &said, "once");
        assert_eq!(title, "Pause the task “Each morning”");
        assert_eq!(client.result(), ("Done.".to_owned(), false));
        let paused = (server
            .shared
            .tasks
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .tasks
            .iter())
        .any(|t| t.id == 2 && t.paused);
        assert!(paused);
        client.call("change_task", &json!({"id": 1, "change": "remove"}));
        answer_card(&server, &said, "no");
        assert!(client.result().1, "turned down, it stays");
        client.call("change_task", &json!({"id": 9, "change": "run"}));
        assert!(client.result().0.contains("No task has that id"));
        // Never allowed always: a yes is for this once.
        client.call("change_task", &json!({"id": 2, "change": "resume"}));
        answer_card(&server, &said, "always");
        assert_eq!(client.result(), ("You did not allow it".to_owned(), true));
        let mut outside = Client::new(home.path(), None);
        outside.call("change_task", &json!({"id": 2, "change": "resume"}));
        assert_eq!(outside.result(), (OUTSIDE.to_owned(), true));
    }

    #[test]
    fn a_workflow_is_listed_and_begun_on_the_input_the_card_shows_and_its_run_told() {
        let home = tempfile::tempdir().unwrap();
        let flows = crate::workflows::folder(home.path());
        std::fs::create_dir(&flows).unwrap();
        let ask = json!({"about": "Ship it", "steps": [
            {"ask": {"name": "go", "title": "Go?", "choices": ["Yes"]}},
            {"run": {"name": "push", "command": "push --token s3cret"}}]});
        std::fs::write(flows.join("release.json"), ask.to_string()).unwrap();
        std::fs::write(flows.join("broken.json"), "{").unwrap();
        let (server, said, mut client) = in_session(home.path(), home.path());
        client.call("list_workflows", &json!({}));
        let (listed, _) = client.result();
        let listed: serde_json::Value = serde_json::from_str(&listed).unwrap();
        let names: Vec<_> = (listed["workflows"].as_array().unwrap().iter())
            .map(|f| f["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["broken", "release"]);
        assert!(listed.to_string().contains("s3cret"));
        // One that may only read is not told a command.
        let mut outside = Client::new(home.path(), None);
        outside.call("list_workflows", &json!({}));
        let (read, _) = outside.result();
        assert!(
            read.contains("release") && !read.contains("s3cret"),
            "{read}"
        );
        client.call(
            "start_workflow",
            &json!({"workflow": "release", "input": "v2; $(touch pwned)"}),
        );
        assert_eq!(
            answer_card(&server, &said, "once"),
            "Run the workflow “release” on “v2; $(touch pwned)”"
        );
        assert_eq!(client.result(), ("Run 1 began.".to_owned(), false));
        for _ in 0..250 {
            client.call("list_workflows", &json!({}));
            if client.result().0.contains("\"asking\"") {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("the run never waited on its question");
    }
}
