import subprocess
import sys
from pathlib import Path

SRC = "crates/lumen-server/src/"
STORE = "crates/lumen-store/src/"

SOURCES = [
    ("left out files are not recorded", SRC + "sources.rs",
     "        self.record_left_out(source, &run, &scan, &known)?;\n", "",
     "sources", ["every_file_that_could_not_be_read_has_its_reason"]),
    ("a rename to another kind keeps the old text", SRC + "sources.rs",
     "is_read(old.state) && classify(Path::new(&old.path)) == classify(&file.file)", "is_read(old.state)",
     "sources", ["a_renamed_file_of_another_kind_is_read_again"]),
    ("an empty folder is taken as emptied", SRC + "sources.rs",
     "    if scan.is_empty() && !known.is_empty() {\n        return None;\n    }\n", "",
     "sources", ["a_folder_that_cannot_be_reached_keeps_its_files"]),
    ("another drive is not noticed", SRC + "sources.rs",
     "last_drive != place.drive && most_are_gone", "last_drive.is_none() && most_are_gone",
     "sources", ["a_folder_that_cannot_be_reached_keeps_its_files"]),
    ("another drive is not noticed by the compare", SRC + "sources.rs",
     "last_drive != place.drive && most_are_gone", "last_drive.is_none() && most_are_gone",
     "watch", ["a_connected_drive_that_is_gone_deletes_nothing_even_with_a_file_in_its_place"]),
    ("a new drive number alone stops the compare", SRC + "sources.rs",
     " && most_are_gone(known, listing)", "",
     "watch", ["a_connected_drive_that_is_gone_deletes_nothing_even_with_a_file_in_its_place"]),
    ("the first batch is as large as the others", SRC + "sources.rs",
     "let mut size = FIRST_BATCH;", "let mut size = NEXT_BATCHES;",
     "sources", ["the_first_files_answer_while_the_rest_is_read"]),
    ("the oldest files are read first", SRC + "sources.rs",
     "b.modified_at.cmp(&a.modified_at)", "a.modified_at.cmp(&b.modified_at)",
     "sources", ["the_first_files_answer_while_the_rest_is_read"]),
    ("a deleted source stays in the index", SRC + "sources.rs",
     "Some(collection) => self.forget_removed(&collection).await,", "Some(_) => Ok(()),",
     "sources", ["a_deleted_source_leaves_search_and_its_files_stay_on_disk"]),
    ("two folders of one name share a prefix", SRC + "sources.rs",
     ".filter(|prefix| !taken.contains(prefix))", ".filter(|_| true)",
     "sources", ["a_deleted_source_leaves_search_and_its_files_stay_on_disk"]),
    ("files read after the delete are kept", SRC + "sources.rs",
     "        self.store.drop_unheld(&source.workspace_id, &read)?;\n", "        let _ = &read;\n",
     "sources", ["a_source_deleted_while_it_is_read_leaves_nothing_behind"]),
    ("files compared after the delete are kept", SRC + "sources.rs",
     "        self.store.drop_unheld(&source.workspace_id, &read)?;\n", "        let _ = &read;\n",
     "watch", ["a_folder_removed_while_it_is_compared_leaves_nothing"]),
    ("overlapping folders are accepted", SRC + "sources.rs",
     ".find(|s| shown.starts_with(&s.location) || Path::new(&s.location).starts_with(&shown))", ".find(|_| false)",
     "sources", ["an_estimate_counts_the_files_and_adds_nothing"]),
    ("system folders are accepted", SRC + "sources.rs",
     "if let Some(reason) = refusal(&folder) {", "if let Some(reason) = refusal(&folder).filter(|_| false) {",
     "sources", ["an_estimate_counts_the_files_and_adds_nothing"]),
    ("the largest group is shown last", SRC + "sources.rs",
     "groups.sort_by_key(|g| std::cmp::Reverse(g.count));", "groups.sort_by_key(|g| g.count);",
     "sources", ["an_estimate_counts_the_files_and_adds_nothing"]),
    ("a cut off run is shown as ready", SRC + "api/sources.rs",
     "last_run.first().is_none_or(|run| run.ended_at.is_none())", "last_run.is_empty()",
     "sources", ["a_sync_that_was_cut_off_is_shown_as_stopped"]),
    ("reading does not continue after a restart", SRC + "sources.rs",
     "in self.store.sources_to_continue(LOCAL_WORKSPACE)? {",
     "in self.store.sources_to_continue(LOCAL_WORKSPACE)?.into_iter().take(0) {",
     "sources", ["reading_continues_by_itself_after_a_restart"]),
    ("one file means the whole folder", SRC + "sources.rs",
     "self.file_to_read(source, path).await?\n", "self.file_to_read(source, path).await?.filter(|_| false)\n",
     "sources", ["one_file_can_be_tried_again_alone"]),
    ("one file is read alone after a cut off run", SRC + "sources.rs",
     "if !finished\n            || source.status", "if source.status",
     "sources", ["one_file_can_be_tried_again_alone"]),
    ("a delete forgets the files that were being read", STORE + "source.rs",
     "document_id IS NOT NULL AND state <> 'removed'\"", "document_id IS NOT NULL AND state IN ('ok', 'partial')\"",
     "sources", ["a_source_deleted_after_its_import_was_cut_off_leaves_search"]),
    ("the workspace of a source is not checked", STORE + "source.rs",
     "ON p.id = s.project_id WHERE s.workspace_id = ?1 AND", "ON p.id = s.project_id WHERE ?1 = ?1 AND",
     "sources", ["a_source_of_another_workspace_is_not_there"]),
    ("the groups of a key are not checked", SRC + "access.rs",
     ".filter(|s| self.sees(caller, Some(&s.collection_id)))", ".filter(|_| true)",
     "sources", ["sources_follow_the_groups_and_roles_of_a_key"]),
    ("the role of a key is not checked", SRC + "access.rs",
     "let source = self.readable_source(caller, id)?;\n        caller.require(Role::Admin)?;\n",
     "let source = self.readable_source(caller, id)?;\n",
     "sources", ["sources_follow_the_groups_and_roles_of_a_key"]),
    ("everybody sees where the folder is", SRC + "api/sources.rs",
     "location: caller\n            .require(Role::Admin)\n            .is_ok()\n            .then_some(source.location),",
     "location: Some(source.location),",
     "sources", ["sources_follow_the_groups_and_roles_of_a_key"]),
    ("a folder is read twice at once", SRC + "sources.rs",
     "            return None;\n        }\n        syncs.insert(", "        }\n        syncs.insert(",
     "watch", ["a_check_asked_for_during_a_compare_starts_no_second_run",
               "a_compare_waits_for_the_check_that_reads_the_folder"]),
    ("a repeated request is forgotten", SRC + "background.rs",
     "            asked_again.insert(job.id.clone());\n", "",
     "background", ["work_asked_for_while_it_runs_runs_once_more"]),
    ("background work cannot be paused", SRC + "api/background.rs",
     "        e.pause_background()?;\n", "",
     "api", ["background_work_can_be_paused_and_resumed"]),
    ("background work cannot be resumed", SRC + "api/background.rs",
     "        e.resume_background()?;\n", "",
     "api", ["background_work_can_be_paused_and_resumed"]),
    ("everybody sees the background work", SRC + "api/background.rs",
     "    caller.require_everything()?;\n    Ok(Json", "    let _ = caller;\n    Ok(Json",
     "api", ["backup_and_background_routes_need_an_admin_of_every_group"]),
    ("everybody pauses the background work", SRC + "api/background.rs",
     "    caller.require_everything()?;\n    if body.paused", "    let _ = caller;\n    if body.paused",
     "api", ["backup_and_background_routes_need_an_admin_of_every_group"]),
]

TRACE = """    e.store.insert_trace(
        &serde_json::from_value(serde_json::json!({
            "id": "proof", "kind": "search", "origin": "app", "query": asked.q,
            "abstained": false, "hits": [], "sources": [], "claims": [], "created_at": 1,
            "timings": lumen_core::events::StageTimings::default()
        }))
        .unwrap(),
    )?;
    Ok(Json(out))
"""

SEARCH = [
    ("the text of a result is cut to nothing", SRC + "api/search.rs",
     "text: excerpt(&f.text, &query),", "text: String::new(),",
     "search", ["files_conversations_and_results_are_found_as_plain_text"]),
    ("the limit is not kept", SRC + "api/search.rs",
     ".take(limit).collect();", ".collect();",
     "search", ["files_conversations_and_results_are_found_as_plain_text"]),
    ("files are searched only by word", SRC + "api/search.rs",
     "self.retrieve(&request(None))", "self.retrieve(&request(Some(false)))",
     "search", ["a_file_is_found_without_a_word_of_the_question_in_it"]),
    ("a file found by meaning counts as found by word", SRC + "api/search.rs",
     "by_word: hit.keyword_rank.is_some()", "by_word: true",
     "search", ["a_file_is_found_without_a_word_of_the_question_in_it"]),
    ("files of other projects are found", STORE + "search.rs",
     "(?2 IS NULL OR p.id = ?2))", "(?2 IS NULL OR p.id = ?2 OR 1))",
     "search", ["a_search_stays_in_the_project_it_names"]),
    ("conversations of other projects are found", STORE + "search.rs",
     "(?2 IS NULL OR c.project_id = ?2)", "(?2 IS NULL OR c.project_id = ?2 OR 1)",
     "search", ["a_search_stays_in_the_project_it_names"]),
    ("results of other projects are found", STORE + "search.rs",
     "(?2 IS NULL OR o.project_id = ?2)", "(?2 IS NULL OR o.project_id = ?2 OR 1)",
     "search", ["a_search_stays_in_the_project_it_names"]),
    ("an archived project is searched when it is named", SRC + "api/search.rs",
     ".filter(|p| p.status == ProjectStatus::Archived)", ".filter(|_| false)",
     "search", ["what_was_archived_deleted_or_removed_is_not_found"]),
    ("files of an archived project are found", STORE + "search.rs",
     "p.workspace_id = ?1 AND p.status = 'active'\n", "p.workspace_id = ?1\n",
     "search", ["what_was_archived_deleted_or_removed_is_not_found"]),
    ("a key finds files it may not read", SRC + "api/search.rs",
     "readable\n                    .iter()\n                    .any(|c| c.id == place.collection_id && c.document_count > 0)",
     "!place.collection_id.is_empty()",
     "search", ["a_key_finds_only_what_it_may_read"]),
    ("a key finds the conversations of others", SRC + "api/search.rs",
     "(!caller.sees_everything()).then(|| caller.principal())", "None::<String>",
     "search", ["a_key_finds_only_what_it_may_read"]),
    ("an empty question is accepted", SRC + "api/search.rs",
     "query.is_empty() || query.chars()", "query.chars()",
     "search", ["a_search_that_makes_no_sense_is_refused"]),
    ("a very long question is accepted", SRC + "api/search.rs",
     "query.is_empty() || query.chars().count() > MAX_QUERY_CHARS", "query.is_empty()",
     "search", ["a_search_that_makes_no_sense_is_refused"]),
    ("a collection that failed is not named", SRC + "api/search.rs",
     "                    out.not_searched.push(place.name);\n", "",
     "search", ["a_collection_that_cannot_be_searched_is_named_and_the_rest_is_found"]),
    ("the question is kept as a trace", SRC + "api/search.rs",
     "    Ok(Json(out))\n", TRACE,
     "search", ["a_search_leaves_no_trace_of_the_question"]),
    ("no search by word when the meaning fails", SRC + "api/search.rs",
     "                tracing::warn!(collection, \"search by meaning failed: {e}\");\n",
     "                if true {\n                    return Err(e);\n                }\n",
     "search", ["files_are_searched_by_word_when_the_search_by_meaning_does_not_load"]),
    ("a search only by word is not named", SRC + "api/search.rs",
     "                out.words_only.push(place.name.clone());\n", "",
     "search", ["files_are_searched_by_word_when_the_search_by_meaning_does_not_load"]),
]

HALF = [f for f in SOURCES if f[4] == "sources"]
REVIEW = [
    ("a reader that ends clears nothing", SRC + "sources.rs",
     "            running.end().await;\n", "            drop(running);\n",
     "sources", ["a_source_deleted_while_a_batch_fails_leaves_nothing_behind", "a_source_deleted_while_it_is_read_leaves_nothing_behind"]),
    ("a compare that ends clears nothing", SRC + "watch.rs",
     "            running.end().await;\n", "            drop(running);\n",
     "watch", ["a_folder_removed_while_it_is_compared_leaves_nothing"]),
    ("a start finishes no removal", SRC + "sources.rs",
     "for source in removed {", "for source in removed.into_iter().take(0) {",
     "sources", ["a_removal_that_was_cut_off_is_finished_at_the_next_start", "a_removal_that_cannot_be_finished_now_succeeds_and_is_finished_later"]),
    ("an error in the clearing fails the request", SRC + "sources.rs",
     "self.finish_removal_or_warn(&source.id).await;", "self.finish_removal(&source.id).await?;",
     "sources", ["a_removal_that_cannot_be_finished_now_succeeds_and_is_finished_later"]),
    ("the indexes are not cleared", SRC + "sources.rs",
     "            self.forget_removed(&collection).await?;\n", "            let _ = &collection;\n",
     "sources", ["a_deleted_source_leaves_search_and_its_files_stay_on_disk", "a_removal_that_was_cut_off_is_finished_at_the_next_start"]),
    ("a link in place of the folder is followed", SRC + "sources.rs",
     "if !same || refusal(&folder).is_some() {", "if !same && refusal(&folder).is_some() {",
     "watch", ["a_folder_replaced_by_a_link_is_not_compared"]),
    ("a folder that is refused now is read", SRC + "sources.rs",
     "if !same || refusal(&folder).is_some() {", "if !same {",
     "sources", ["a_folder_that_became_a_browser_profile_is_not_read_again"]),
    ("everybody sees the text of an error", SRC + "api/sources.rs",
     "Some(SyncState::Stopped(problem)) if admin =>", "Some(SyncState::Stopped(problem)) if admin || !admin =>",
     "sources", ["only_an_admin_sees_the_text_of_an_error"]),
]
SETS = {
    "review": REVIEW,
    "sources-a": HALF[: len(HALF) // 2],
    "sources-b": HALF[len(HALF) // 2 :],
    "rest": [f for f in SOURCES if f[4] != "sources"],
    "search": SEARCH,
}


def run(suite, names):
    command = ["cargo", "test", "-p", "lumen-server", "--test", suite, "--", "--exact", *names]
    done = subprocess.run(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, timeout=2400)
    return done.returncode, done.stdout


def failed_tests(output, names):
    return [n for n in names if f"test {n} ... FAILED" in output]


def reason(output):
    lines = output.splitlines()
    at = next((i for i, line in enumerate(lines) if "panicked at" in line), None)
    return "" if at is None else " | ".join(line.strip() for line in lines[at : at + 4])[:260]


def main(name, root):
    root = Path(root)
    faults = SETS[name]
    wrong = 0
    for title, file, old, _, _, _ in faults:
        count = (root / file).read_text(encoding="utf-8").count(old)
        if count != 1:
            print(f"{title}: found {count} times in {file}")
            wrong += 1
    if wrong or "--check" in sys.argv:
        return wrong
    for suite in dict.fromkeys(f[4] for f in faults):
        names = sorted({n for f in faults if f[4] == suite for n in f[5]})
        code, output = run(suite, names)
        print(f"without a fault, {suite}: {output.strip().splitlines()[-1]}", flush=True)
        if code or f"{len(names)} passed" not in output:
            print(output[-6000:])
            return 1
    for title, file, old, new, suite, names in faults:
        path = root / file
        text = path.read_text(encoding="utf-8")
        path.write_text(text.replace(old, new), encoding="utf-8", newline="\n")
        try:
            _, output = run(suite, names)
        finally:
            path.write_text(text, encoding="utf-8", newline="\n")
        for test in names:
            if test in failed_tests(output, names):
                verdict = "FAILS AS IT SHOULD"
            elif "could not compile" in output:
                verdict = "DOES NOT COMPILE"
                print(output[-2500:])
            else:
                verdict = "STILL PASSES"
            wrong += verdict != "FAILS AS IT SHOULD"
            print(f"{verdict} | {title} | {test} | {reason(output)}", flush=True)
    return wrong


sys.exit(1 if main(sys.argv[1], sys.argv[2]) else 0)
