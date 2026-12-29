//! citeproc-js, running in QuickJS on a thread of its own. The script goes deep, and the threads the app
//! works on have too little stack for it.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    sync::{
        Mutex, PoisonError,
        mpsc::{Receiver, Sender, channel},
    },
    thread,
    time::{Duration, Instant},
};

use icu_collator::{
    Collator, CollatorBorrowed, CollatorPreferences,
    options::{AlternateHandling, CollatorOptions, Strength},
    preferences::CollationNumericOrdering,
};
use rquickjs::{CatchResultExt, Context, Ctx, Function, Runtime, context::EvalOptions};

const CITEPROC: &str = include_str!("citeproc/citeproc.js");
const BRIDGE: &str = include_str!("bridge.js");

/// The script's stack, and that of its thread, which QuickJS itself uses too.
const SCRIPT_STACK: usize = 24 << 20;
const THREAD_STACK: usize = 32 << 20;
const MEMORY: usize = 1 << 30;
/// Unused objects are looked for after this much new memory. The usual 256 KB makes the script slower.
const GARBAGE: usize = 64 << 20;
/// A style that takes longer is given up.
const TIME: Duration = Duration::from_secs(60);

/// Records have more time the more there are: about 50 ms each for the Chicago style, of some 250 bytes.
// ponytail: QuickJS takes some 20 s over 500 sources. Format only what is asked for if that is too slow.
fn time_for(asked: &str) -> Duration {
    TIME + Duration::from_millis(asked.len() as u64)
}

struct Job {
    call: &'static str,
    asked: String,
    answer: Sender<Result<String, String>>,
}

/// The thread ends when this is dropped.
pub struct Engine {
    jobs: Mutex<Sender<Job>>,
}

impl Engine {
    pub fn start() -> Result<Engine, String> {
        let (jobs, asked) = channel();
        let work = move || {
            // Without an engine, dropping the jobs says so to whoever asks.
            if let Err(why) = run(&asked) {
                eprintln!("citations: {why}");
            }
        };
        let thread = thread::Builder::new().name("citations".to_string()).stack_size(THREAD_STACK);
        thread.spawn(work).map_err(|e| e.to_string())?;
        Ok(Engine { jobs: Mutex::new(jobs) })
    }

    /// Calls a function of `bridge.js`, with JSON in and out. The error is the script's.
    pub fn call(&self, call: &'static str, asked: String) -> Result<String, String> {
        let stopped = || "the citation processor stopped".to_string();
        let (answer, made) = channel();
        let sent = self.jobs.lock().unwrap_or_else(PoisonError::into_inner).send(Job { call, asked, answer });
        sent.map_err(|_| stopped())?;
        made.recv().map_err(|_| stopped())?
    }
}

fn run(jobs: &Receiver<Job>) -> rquickjs::Result<()> {
    let runtime = Runtime::new()?;
    runtime.set_max_stack_size(SCRIPT_STACK);
    runtime.set_memory_limit(MEMORY);
    runtime.set_gc_threshold(GARBAGE);
    let end = Rc::new(Cell::new(Instant::now() + TIME));
    let limit = end.clone();
    runtime.set_interrupt_handler(Some(Box::new(move || Instant::now() > limit.get())));
    let context = Context::full(&runtime)?;
    context.with(|ctx| {
        let collators = RefCell::new(HashMap::new());
        let collate = move |a: String, b: String, lang: String, loose: bool| -> i32 {
            let mut collators = collators.borrow_mut();
            let collator = collators.entry((lang, loose)).or_insert_with_key(|(lang, loose)| collator(lang, *loose));
            collator.as_ref().map_or_else(|| a.cmp(&b), |collator| collator.compare(&a, &b)) as i32
        };
        ctx.globals().set("collate", Function::new(ctx.clone(), collate)?)?;
        script(&ctx, &format!("var module = {{ exports: {{}} }};\n{CITEPROC}\n;var CSL = module.exports;"))?;
        script(&ctx, BRIDGE)
    })?;
    for job in jobs {
        end.set(Instant::now() + time_for(&job.asked));
        let made = context.with(|ctx| {
            ctx.globals().set("asked", job.asked).map_err(|e| e.to_string())?;
            let call = format!("JSON.stringify(bridge.{}(JSON.parse(asked))) || 'null'", job.call);
            ctx.eval_with_options::<String, _>(call, loose()).catch(&ctx).map_err(|e| message(&e.to_string()))
        });
        // Whoever asked may be gone.
        job.answer.send(made).ok();
    }
    Ok(())
}

/// citeproc-js is not written for the strict mode.
fn loose() -> EvalOptions {
    let mut options = EvalOptions::default();
    options.strict = false;
    options
}

fn script(ctx: &Ctx, source: &str) -> rquickjs::Result<()> {
    ctx.eval_with_options::<(), _>(source, loose())
}

/// The first line of an error of the script, without what follows it: where it happened.
fn message(error: &str) -> String {
    let line = error.lines().next().unwrap_or_default();
    line.trim_start_matches("Error:").trim().trim_end_matches('.').to_string()
}

/// The order of texts in a language. `loose` is what citeproc-js asks to sort by: letters whatever their case
/// and accents, numbers by their value, and no punctuation.
fn collator(lang: &str, loose: bool) -> Option<CollatorBorrowed<'static>> {
    let locale: icu_locale_core::Locale = lang.parse().unwrap_or(icu_locale_core::Locale::UNKNOWN);
    let mut preferences = CollatorPreferences::from(&locale);
    let mut options = CollatorOptions::default();
    if loose {
        preferences.numeric_ordering = Some(CollationNumericOrdering::True);
        options.strength = Some(Strength::Primary);
        options.alternate_handling = Some(AlternateHandling::Shifted);
    }
    Collator::try_new(preferences, options).ok()
}
