<p align="center">
  <img src="../../IDEs/DaedalusRust/packaging/icons/daedalus-64.png" alt="" width="40" align="middle">&nbsp;
  <b>Daedalus Learn</b>: programming tasks checked on your own computer.
</p>

Daedalus Learn is the learning app of the Daedalus family: short tasks in Python, JavaScript, C, C++,
Rust, Go and Java, grouped into five tracks (Programming, Web Development, Data Science, Cyber Security,
IT and Software). Write a solution, press **Check** (Ctrl+Enter), and it is compiled and run against
every test case on your machine. It is native (Rust + egui), offline and AI-free.

## Skills memory

Every check is stored in a small local graph (`<data>/daedalus-learn/memory.db`, SQLite):

- nodes: tasks, skills (`loops`, `recursion`, `parsing`…) and mistakes (`wrong output`,
  `compile error`, `runtime error`, `too slow`);
- edges: *task practises skill*, *skill stumbled on mistake* (counted);
- attempts: when, how many cases passed.

From it the app shows your skills weakest first, with the mistake you make most on each, and writes a
**compact context**: a profile of a few hundred characters (solved count, strong and weak skills, the
next tasks that train the weak ones). Paste it into any assistant instead of re-explaining what you know.
**Export graph** writes `skills-graph.json` in node-link format (`nodes` + `links`), which graphify and
networkx read. Nothing leaves your computer; *Forget my progress* clears it.

## Your own tasks

Put TOML files in `<config>/daedalus-learn/tasks/` (any sub-folder) and press ↻. A task with the id of a
built-in one replaces it.

```toml
id = "py-sum"
title = "Add two numbers"
track = "Programming"        # Programming, Web Development, Data Science, Cyber Security, IT and Software
language = "python"          # python, javascript, c, cpp, rust, go, java
level = 1                    # 1 easy, 2 medium, 3 hard
skills = ["input", "arithmetic"]
prompt = """Read two integers, one per line, and print their sum."""
hint = "int(input())"
starter = """a = int(input())
"""

[[case]]
input = "2\n3\n"
output = "5"
```

Output is compared line by line, ignoring trailing spaces and blank lines at the end. Each run has a
10-second limit and compiling 2 minutes.

## What a check needs

The language's own tool on your PATH: `python3` (`python` on Windows), `node`, `cc`, `c++`, `rustc`,
`go` or `java`. If one is missing, Learn says which; Daedalus HUB's Doctor tab lists what is installed.

## Build

```sh
../../IDEs/DaedalusRust/scripts/cargo-safe build --release --offline   # ./target/release/daedalus-learn
../../IDEs/DaedalusRust/scripts/cargo-safe test --offline              # runs every built-in task's reference solution
```

Learn uses `../../IDEs/DaedalusRust/crates/daedalus-{core,ui}` by path, like Daedalus HUB.

## License

MIT or Apache-2.0, at your option.
