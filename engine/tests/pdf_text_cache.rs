//! The PDF text is extracted once per file until the file changes. A fake
//! `pdftotext` on PATH counts and slows each extraction like the real one
//! (about 50 ms a file on the owner's Mac); the files hold canary bytes only.

mod app;

use std::path::{Path, PathBuf};
use std::time::Instant;

use app::{Env, set};
use cashcast_engine::pdf;
use cashcast_engine::pdf::sunlife;

/// A fake `pdftotext` that prints a canary line after `delay` seconds.
fn fake_tool(env: &Env, delay: &str) {
    let dir = env.tmp.join("fake-bin");
    std::fs::create_dir_all(&dir).unwrap();
    let tool = dir.join("pdftotext");
    std::fs::write(
        &tool,
        format!("#!/bin/sh\nsleep {delay}\nprintf 'CANARY synthetic statement text\\n'\n"),
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
    let old = std::env::var("PATH").unwrap_or_default();
    set("PATH", &format!("{}:{old}", dir.display()));
}

fn pdfs(dir: &Path, n: usize) -> Vec<PathBuf> {
    std::fs::create_dir_all(dir).unwrap();
    (0..n)
        .map(|i| {
            let p = dir.join(format!("canary-statement-{i:03}.pdf"));
            std::fs::write(&p, format!("%PDF-1.4 canary {i}")).unwrap();
            p
        })
        .collect()
}

#[test]
fn a_pdf_is_read_once_and_a_changed_file_drops_only_its_own_entry() {
    let env = Env::new();
    fake_tool(&env, "0");
    let files = pdfs(&env.tmp.join("inbox"), 3);
    pdf::forget_text_cache();
    let base = pdf::extractions();

    for f in &files {
        assert!(pdf::text_of(f).unwrap().contains("CANARY"));
    }
    for f in &files {
        pdf::text_of(f).unwrap();
    }
    assert_eq!(pdf::extractions() - base, 3, "a second read runs nothing");

    // One file changes (its size changes): only it is read again.
    std::fs::write(&files[1], "%PDF-1.4 canary changed and longer").unwrap();
    for f in &files {
        pdf::text_of(f).unwrap();
    }
    assert_eq!(pdf::extractions() - base, 4, "only the changed file ran");

    // A file that is gone is never answered from memory and never kept.
    std::fs::remove_file(&files[2]).unwrap();
    let _ = pdf::text_of(&files[2]);
    let _ = pdf::text_of(&files[2]);
    assert_eq!(
        pdf::extractions() - base,
        6,
        "a removed file runs each time"
    );
}

#[test]
fn a_second_pass_over_133_pdfs_costs_no_extractions() {
    let env = Env::new();
    // The real tool takes about 50 ms a file (133 PDFs took 6,690 ms).
    fake_tool(&env, "0.05");
    let dir = env.tmp.join("inbox");
    pdfs(&dir, 133);
    pdf::forget_text_cache();
    let base = pdf::extractions();

    // The Sun Life pass reads every PDF's text, as the history check does a
    // second time after the exports pass.
    let first = Instant::now();
    sunlife::snapshots(&dir);
    let first_ms = first.elapsed().as_millis();
    let second = Instant::now();
    sunlife::snapshots(&dir);
    let second_ms = second.elapsed().as_millis();
    println!(
        "pdf text cache: files=133 first_pass_ms={first_ms} second_pass_ms={second_ms} extractions={}",
        pdf::extractions() - base
    );
    assert_eq!(pdf::extractions() - base, 133, "each PDF runs once");
    assert!(
        second_ms * 10 < first_ms && second_ms < 500,
        "second pass {second_ms} ms vs first {first_ms} ms"
    );
}

#[test]
fn prefetch_reads_many_pdfs_at_once_and_each_runs_once() {
    let env = Env::new();
    fake_tool(&env, "0.05");
    let files = pdfs(&env.tmp.join("inbox"), 133);
    pdf::forget_text_cache();
    let base = pdf::extractions();
    let t = Instant::now();
    pdf::prefetch_text(&files);
    let ms = t.elapsed().as_millis();
    println!("pdf prefetch: files=133 ms={ms} (one after another: about 6,650 ms)");
    assert_eq!(pdf::extractions() - base, 133, "each PDF runs once");
    assert!(
        ms < 3000,
        "133 PDFs took {ms} ms: they were not read at once"
    );
    // The loaders that follow find every text kept.
    for f in &files {
        pdf::text_of(f).unwrap();
    }
    assert_eq!(
        pdf::extractions() - base,
        133,
        "the second look runs nothing"
    );
}
