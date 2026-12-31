//! One graph on many models. One that fails does not stop the others.
use crate::{ErrorFormat, Options, Result, Session, iteration::Workspace, load, render};
use matdesk::{ErrorReport, choice_name, chooses_model, export::Image};
use std::path::Path;

/// The options for one of the models.
fn alone(opts: &Options, model: &str) -> Options {
    let mut opts = opts.clone();
    opts.on.clear();
    opts.sets.push(("model".into(), model.into()));
    opts
}
/// A different name for each, before anything is made.
fn names(opts: &Options) -> Result<Vec<String>> {
    debug_assert!(opts.on.iter().all(|m| chooses_model(m)));
    let names: Vec<_> = opts.on.iter().map(|m| choice_name(m)).collect();
    // Folders are told apart as Windows does it, so that a set of maps can move there.
    let lower: Vec<_> = names.iter().map(|n| n.to_lowercase()).collect();
    if let Some(name) = matdesk::repeated(&lower) {
        return Err(
            format!("two models are called {name}; rename one, or run them one by one").into(),
        );
    }
    if let Some((name, why)) = names.iter().find_map(|n| Some((n, matdesk::refused(n)?))) {
        return Err(format!("{name}: {why}; rename that model").into());
    }
    Ok(names)
}
/// Run `work` for every model, say at once which one fails and why, and count at the end.
fn each(
    opts: &Options,
    names: &[String],
    mut work: impl FnMut(&Options, &str) -> Result<()>,
) -> Result<Vec<String>> {
    let mut failed: Vec<String> = vec![];
    let mut last = String::new();
    for (model, name) in opts.on.iter().zip(names) {
        let Err(error) = work(&alone(opts, model), name) else {
            continue;
        };
        failed.push(name.clone());
        let mut report = match error.downcast_ref::<matdesk::Error>() {
            Some(error) => error.report(),
            None => ErrorReport::simple("cli", error.to_string()),
        };
        // A mistake in the graph is the same for all.
        let known = std::mem::replace(&mut last, report.text.clone()) == report.text;
        report.text = match known {
            true => format!("{name}: the same"),
            false => format!("{name}: {}", report.text),
        };
        match opts.error_format {
            ErrorFormat::Text => eprintln!("matdesk: {}", report.text),
            ErrorFormat::Json => eprintln!("{}", report.to_json()),
        }
    }
    Ok(failed)
}
fn count(failed: &[String], all: usize) -> Result<()> {
    match failed {
        [] => Ok(()),
        failed => Err(format!(
            "{} of {all} models failed: {}",
            failed.len(),
            failed.join(", ")
        )
        .into()),
    }
}

/// `--pbr` with a folder for each model.
pub fn export(args: &[String], dir: &str, opts: &Options, workspace: &mut Workspace) -> Result<()> {
    let names = names(opts)?;
    let failed = each(opts, &names, |opts, name| {
        let mut args = args.to_vec();
        args[4] = matdesk::shown(&Path::new(dir).join(name));
        render(&args, opts, workspace)
    })?;
    count(&failed, names.len())
}

/// Every model in a picture of its own, side by side.
pub fn sheet(
    file: &str,
    path: &str,
    opts: &Options,
    workspace: &mut Workspace,
    picture: impl Fn(&mut Session) -> Result<Image>,
) -> Result<Image> {
    let names = names(opts)?;
    let mut pictures = vec![];
    let failed = each(opts, &names, |opts, name| {
        let image = picture(load(file, opts, workspace, Some(path))?)?;
        pictures.push((name.to_owned(), image));
        Ok(())
    })?;
    if pictures.is_empty() {
        count(&failed, names.len())?;
    } else if !failed.is_empty() {
        eprintln!("matdesk: not in the picture: {}", failed.join(", "));
    }
    let columns = match pictures.len() {
        1..=3 => pictures.len(),
        4 => 2,
        n => n.div_ceil(2).min(4),
    };
    Ok(matdesk::sheet(&pictures, columns))
}
