//! A small pretend project to try things on safely.

use std::fs;
use std::path::Path;

use crate::error::unwritable;
use crate::{Git, Repository, Result};

const CART: &str = "// Adds up the cart\nexport function total(items) {\n  let sum = 0;\n  for (const item of items) {\n    sum += item.price;\n  }\n  return sum;\n}\n";
const HOME: &str = "<h1>Little Shop</h1>\n<p>Welcome! Have a look around.</p>\n";

impl Repository {
    /// Makes the practice project in `parent`, or opens the one that is already there.
    pub fn practice(git: Git, parent: &Path) -> Result<Self> {
        let folder = parent.join("little-shop");
        if !folder.join(".git").exists() {
            fs::create_dir_all(&folder).map_err(unwritable)?;
            build(&git, parent, &folder)?;
        }
        Self::open(git, &folder)
    }
}

fn build(git: &Git, parent: &Path, folder: &Path) -> Result<()> {
    let run = |folder: &Path, args: &[&str]| git.change(folder, args).map(|_| ());
    let write = |folder: &Path, name: &str, text: &str| {
        fs::write(folder.join(name), text).map_err(unwritable)
    };
    let commit = |folder: &Path, message: &str| {
        run(folder, &["add", "--all"])?;
        run(
            folder,
            &["-c", "commit.gpgSign=false", "commit", "--quiet", "--no-verify", "-m", message],
        )
    };

    Repository::create(git, folder)?;
    run(folder, &["config", "user.name", "Practice"])?;
    run(folder, &["config", "user.email", "practice@localhost.invalid"])?;
    write(folder, "home.html", HOME)?;
    commit(folder, "Add the home page")?;
    write(folder, "cart.js", CART)?;
    write(folder, "package.json", "{ \"name\": \"little-shop\" }\n")?;
    commit(folder, "Add the cart")?;

    // Two pretend assistants change the same line, so there is a clash to decide.
    let discount = parent.join("little-shop-discounts");
    let discount_text = discount.display().to_string();
    // Left over if an earlier attempt was interrupted.
    run(folder, &["worktree", "prune"])?;
    run(folder, &["worktree", "add", "--quiet", "-b", "discounts", &discount_text])?;
    write(&discount, "cart.js", &CART.replace("item.price;", "item.price * (1 - item.discount);"))?;
    commit(&discount, "Take discounts off the total")?;
    write(&discount, "discounts.md", "Ideas: summer sale, second item half price\n")?;

    run(folder, &["switch", "--quiet", "--create", "amounts"])?;
    write(folder, "cart.js", &CART.replace("item.price;", "item.price * item.amount;"))?;
    commit(folder, "Count how many of each item")?;
    run(folder, &["switch", "--quiet", "main"])?;
    write(folder, "about.html", "<h1>About us</h1>\n")?;
    commit(folder, "Add a page about the shop")?;

    write(folder, "home.html", &HOME.replace("Welcome!", "Welcome to our winter sale!"))?;
    write(folder, "notes.txt", "Ask about opening hours\n")
}
