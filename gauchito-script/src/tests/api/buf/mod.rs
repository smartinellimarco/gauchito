use super::*;

mod columns;
mod edits;
mod marks;
mod motions;
mod queries;

fn error(rt: &ScriptRuntime, source: &str) -> String {
    rt.lua.load(source).set_environment(rt.env.clone()).exec().unwrap_err().to_string()
}
