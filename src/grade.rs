//! Check a solution: write it into a work folder, compile it when the
//! language needs that, and run it once per case with the case's input on
//! stdin. Output is compared after trimming trailing spaces on every line
//! and blank lines at the end. Called only when the user clicks Check.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::tasks::Task;

/// Wall-clock limit per run of the solution.
pub const RUN_LIMIT: Duration = Duration::from_secs(10);
/// Wall-clock limit for compiling.
pub const BUILD_LIMIT: Duration = Duration::from_secs(120);
/// Output kept per stream.
const MAX_OUTPUT: usize = 64 * 1024;

/// How a language is built and run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Runner {
    Python,
    JavaScript,
    C,
    Cpp,
    Rust,
    Go,
    Java,
}

impl Runner {
    pub fn for_language(lang: &str) -> Option<Self> {
        Some(match lang.to_ascii_lowercase().as_str() {
            "python" | "py" => Self::Python,
            "javascript" | "js" | "node" => Self::JavaScript,
            "c" => Self::C,
            "cpp" | "c++" => Self::Cpp,
            "rust" | "rs" => Self::Rust,
            "go" | "golang" => Self::Go,
            "java" => Self::Java,
            _ => return None,
        })
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Python => "Python",
            Self::JavaScript => "JavaScript",
            Self::C => "C",
            Self::Cpp => "C++",
            Self::Rust => "Rust",
            Self::Go => "Go",
            Self::Java => "Java",
        }
    }

    pub fn file_name(self) -> &'static str {
        match self {
            Self::Python => "main.py",
            Self::JavaScript => "main.js",
            Self::C => "main.c",
            Self::Cpp => "main.cpp",
            Self::Rust => "main.rs",
            Self::Go => "main.go",
            Self::Java => "Main.java",
        }
    }

    /// The tool that must be installed (for the "not found" message).
    pub fn tool(self) -> &'static str {
        match self {
            Self::Python if cfg!(windows) => "python",
            Self::Python => "python3",
            Self::JavaScript => "node",
            Self::C => "cc",
            Self::Cpp => "c++",
            Self::Rust => "rustc",
            Self::Go => "go",
            Self::Java => "java",
        }
    }

    fn exe(dir: &Path) -> PathBuf {
        dir.join(if cfg!(windows) { "prog.exe" } else { "prog" })
    }

    /// The compile step, if any.
    fn build(self, dir: &Path) -> Option<Command> {
        let src = dir.join(self.file_name());
        let exe = Self::exe(dir);
        let mut c = match self {
            Self::C => Command::new(self.tool()),
            Self::Cpp => {
                let mut c = Command::new(self.tool());
                c.arg("-std=c++17");
                c
            }
            Self::Rust => {
                let mut c = Command::new("rustc");
                c.args(["--edition", "2021", "-O"]);
                c
            }
            _ => return None,
        };
        c.arg(&src).arg("-o").arg(&exe);
        Some(c)
    }

    fn run(self, dir: &Path) -> Command {
        let src = dir.join(self.file_name());
        match self {
            Self::Python | Self::JavaScript | Self::Java => {
                let mut c = Command::new(self.tool());
                c.arg(&src);
                c
            }
            Self::Go => {
                let mut c = Command::new("go");
                c.arg("run").arg(&src);
                c
            }
            Self::C | Self::Cpp | Self::Rust => Command::new(Self::exe(dir)),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Passed,
    /// Ran, printed something else.
    Wrong,
    /// Exited with an error (status or panic).
    Crashed,
    TimedOut,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CaseResult {
    pub outcome: Outcome,
    pub input: String,
    pub expected: String,
    pub got: String,
    pub stderr: String,
    pub millis: u64,
}

/// Why nothing could be checked, or how each case went.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Report {
    /// The language's tool is not installed.
    Missing(String),
    /// The compiler rejected the code (its messages).
    BuildFailed(String),
    Ran(Vec<CaseResult>),
}

impl Report {
    pub fn passed(&self) -> bool {
        matches!(self, Report::Ran(c) if c.iter().all(|r| r.outcome == Outcome::Passed))
    }

    /// (passed, total) cases.
    pub fn score(&self, total: usize) -> (usize, usize) {
        match self {
            Report::Ran(c) => (
                c.iter().filter(|r| r.outcome == Outcome::Passed).count(),
                total,
            ),
            _ => (0, total),
        }
    }

    /// One word for the skills memory: what went wrong first.
    pub fn mistake(&self) -> Option<&'static str> {
        match self {
            Report::Missing(_) => None,
            Report::BuildFailed(_) => Some("compile error"),
            Report::Ran(c) => c.iter().find_map(|r| match r.outcome {
                Outcome::Passed => None,
                Outcome::Wrong => Some("wrong output"),
                Outcome::Crashed => Some("runtime error"),
                Outcome::TimedOut => Some("too slow"),
            }),
        }
    }
}

/// Lines with trailing spaces removed, without trailing blank lines.
pub fn normalize(s: &str) -> String {
    let lines: Vec<&str> = s.lines().map(str::trim_end).collect();
    let end = lines
        .iter()
        .rposition(|l| !l.is_empty())
        .map_or(0, |i| i + 1);
    lines[..end].join("\n")
}

struct Finished {
    code: Option<i32>,
    stdout: String,
    stderr: String,
    timed_out: bool,
    millis: u64,
}

fn read_capped(mut r: impl Read + Send + 'static) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        let mut chunk = [0u8; 8192];
        while let Ok(n) = r.read(&mut chunk) {
            if n == 0 {
                break;
            }
            if buf.len() < MAX_OUTPUT {
                buf.extend_from_slice(&chunk[..n.min(MAX_OUTPUT - buf.len())]);
            }
        }
        String::from_utf8_lossy(&buf).into_owned()
    })
}

fn execute(
    mut cmd: Command,
    dir: &Path,
    input: &str,
    limit: Duration,
) -> std::io::Result<Finished> {
    let start = Instant::now();
    let mut child = cmd
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        let input = input.to_owned();
        // A program that never reads must not block us: write on a thread.
        std::thread::spawn(move || {
            let _ = stdin.write_all(input.as_bytes());
        });
    }
    let out = child.stdout.take().map(read_capped);
    let err = child.stderr.take().map(read_capped);
    let mut timed_out = false;
    let status = loop {
        if let Some(s) = child.try_wait()? {
            break Some(s);
        }
        if start.elapsed() > limit {
            let _ = child.kill();
            let _ = child.wait();
            timed_out = true;
            break None;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let stdout = out.and_then(|h| h.join().ok()).unwrap_or_default();
    let stderr = err.and_then(|h| h.join().ok()).unwrap_or_default();
    Ok(Finished {
        code: status.and_then(|s| s.code()),
        stdout,
        stderr,
        timed_out,
        millis: start.elapsed().as_millis() as u64,
    })
}

/// Check `code` for `task` in `work` (created and reused per task).
pub fn check(task: &Task, code: &str, work: &Path) -> Report {
    let Some(runner) = Runner::for_language(&task.language) else {
        return Report::Missing(format!("Unknown language {:?}", task.language));
    };
    if let Err(e) = std::fs::create_dir_all(work)
        .and_then(|()| std::fs::write(work.join(runner.file_name()), code))
    {
        return Report::BuildFailed(format!("Cannot write the solution: {e}"));
    }
    let missing = || {
        Report::Missing(format!(
            "{} is needed to check {} tasks: install it, or open Daedalus HUB › Doctor.",
            runner.tool(),
            runner.label()
        ))
    };
    if let Some(build) = runner.build(work) {
        let _ = std::fs::remove_file(Runner::exe(work));
        match execute(build, work, "", BUILD_LIMIT) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return missing(),
            Err(e) => return Report::BuildFailed(e.to_string()),
            Ok(f) if f.timed_out => return Report::BuildFailed("Compiling took too long".into()),
            Ok(f) if f.code != Some(0) => {
                let msg = format!("{}{}", f.stdout, f.stderr);
                return Report::BuildFailed(msg.trim().to_string());
            }
            Ok(_) => {}
        }
    }
    let mut results = Vec::new();
    for case in &task.cases {
        let r = match execute(runner.run(work), work, &case.input, RUN_LIMIT) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return missing(),
            Err(e) => CaseResult {
                outcome: Outcome::Crashed,
                input: case.input.clone(),
                expected: case.output.clone(),
                got: String::new(),
                stderr: e.to_string(),
                millis: 0,
            },
            Ok(f) => {
                let outcome = if f.timed_out {
                    Outcome::TimedOut
                } else if f.code != Some(0) {
                    Outcome::Crashed
                } else if normalize(&f.stdout) == normalize(&case.output) {
                    Outcome::Passed
                } else {
                    Outcome::Wrong
                };
                CaseResult {
                    outcome,
                    input: case.input.clone(),
                    expected: normalize(&case.output),
                    got: normalize(&f.stdout),
                    stderr: f.stderr.trim().to_string(),
                    millis: f.millis,
                }
            }
        };
        results.push(r);
    }
    Report::Ran(results)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizing() {
        assert_eq!(normalize("a  \nb\n\n\n"), "a\nb");
        assert_eq!(normalize("\r\n"), "");
        assert_eq!(normalize("x\r\ny\r\n"), "x\ny");
    }

    fn work(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("daedalus-learn-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn have(tool: &str) -> bool {
        Command::new(tool)
            .arg("--version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok()
    }

    /// Reference solutions for the built-in tasks whose tools are installed
    /// pass every case; wrong ones fail with the right kind of mistake.
    #[test]
    fn reference_solutions_pass() {
        let (tasks, _) = crate::tasks::load_all(None);
        let solutions: &[(&str, &str)] = &[
            ("py-sum", "print(int(input()) + int(input()))\n"),
            (
                "py-fizzbuzz",
                "n=int(input())\nfor i in range(1,n+1):\n    print('FizzBuzz' if i%15==0 else 'Fizz' if i%3==0 else 'Buzz' if i%5==0 else i)\n",
            ),
            (
                "py-reverse-words",
                "print(' '.join(input().split()[::-1]))\n",
            ),
            (
                "py-vowels",
                "print(sum(c in 'aeiou' for c in input().lower()))\n",
            ),
            (
                "py-palindrome",
                "s=[c.lower() for c in input() if c.isalnum()]\nprint('yes' if s==s[::-1] else 'no')\n",
            ),
            (
                "py-mean-median",
                "xs=sorted(float(t) for t in input().split())\nn=len(xs)\nm=xs[n//2] if n%2 else (xs[n//2-1]+xs[n//2])/2\nprint(f'{sum(xs)/n:.2f}')\nprint(f'{m:.2f}')\n",
            ),
            (
                "py-word-frequency",
                "import re,sys\nc={}\nfor w in re.findall('[a-z]+',sys.stdin.read().lower()): c[w]=c.get(w,0)+1\nfor w,n in sorted(c.items(),key=lambda x:(-x[1],x[0]))[:3]: print(w,n)\n",
            ),
            (
                "py-caesar",
                "k=int(input())\nm=input()\no=''\nfor c in m:\n    if c.isalpha():\n        b=ord('a') if c.islower() else ord('A')\n        o+=chr((ord(c)-b+k)%26+b)\n    else: o+=c\nprint(o)\n",
            ),
            (
                "py-password-check",
                "p=input()\nr=[('length',len(p)>=12),('lower',any(c.islower() for c in p)),('upper',any(c.isupper() for c in p)),('digit',any(c.isdigit() for c in p)),('symbol',any(not c.isalnum() for c in p))]\nprint(next((n for n,ok in r if not ok),'ok'))\n",
            ),
            (
                "py-status-codes",
                "import sys\nc={}\nfor l in sys.stdin:\n    f=l.split()\n    if len(f)>=2: k=f[-2][0]+'xx'; c[k]=c.get(k,0)+1\nfor k in sorted(c): print(k,c[k])\n",
            ),
            (
                "py-disk-units",
                "n=int(input())\nif n<1024: print(n,'B')\nelse:\n    x=float(n); u='B'\n    for u in ['KiB','MiB','GiB','TiB']:\n        x/=1024\n        if x<1024: break\n    print(f'{x:.1f} {u}')\n",
            ),
            (
                "js-max",
                "const n=require('fs').readFileSync(0,'utf8').trim().split(/\\s+/).map(Number);console.log(Math.max(...n));\n",
            ),
            (
                "js-slug",
                "const t=require('fs').readFileSync(0,'utf8').trim();console.log(t.toLowerCase().replace(/[^a-z0-9]+/g,'-').replace(/^-|-$/g,''));\n",
            ),
            (
                "c-factorial",
                "#include <stdio.h>\nint main(void){int n;scanf(\"%d\",&n);unsigned long long f=1;for(int i=2;i<=n;i++)f*=i;printf(\"%llu\\n\",f);return 0;}\n",
            ),
            (
                "cpp-sort-numbers",
                "#include <iostream>\n#include <vector>\n#include <algorithm>\nint main(){std::vector<long long> v;long long x;while(std::cin>>x)v.push_back(x);std::sort(v.begin(),v.end());v.erase(std::unique(v.begin(),v.end()),v.end());for(size_t i=0;i<v.size();i++)std::cout<<(i?\" \":\"\")<<v[i];std::cout<<\"\\n\";}\n",
            ),
            (
                "rust-fibonacci",
                "use std::io::Read;\nfn main(){let mut s=String::new();std::io::stdin().read_to_string(&mut s).unwrap();let n:u64=s.trim().parse().unwrap();let (mut a,mut b)=(0u64,1u64);for _ in 0..n{let t=a+b;a=b;b=t;}println!(\"{a}\");}\n",
            ),
            (
                "go-count-lines",
                "package main\nimport (\"fmt\";\"io\";\"os\";\"strings\")\nfunc main(){d,_:=io.ReadAll(os.Stdin);s:=string(d);fmt.Println(strings.Count(s,\"\\n\"),len(strings.Fields(s)),len(d))}\n",
            ),
        ];
        assert_eq!(
            solutions.len(),
            tasks.len(),
            "a reference solution per built-in task"
        );
        let mut checked = 0;
        for (id, code) in solutions {
            let task = tasks.iter().find(|t| t.id == *id).expect(id);
            let runner = Runner::for_language(&task.language).unwrap();
            if !have(runner.tool()) || (runner == Runner::Go && !have("go")) {
                continue;
            }
            let report = check(task, code, &work(id));
            assert!(report.passed(), "{id}: {report:?}");
            checked += 1;
        }
        assert!(checked > 0, "no language tool found to check anything");
    }

    #[test]
    fn failures_are_classified() {
        if !have(Runner::Python.tool()) {
            return;
        }
        let (tasks, _) = crate::tasks::load_all(None);
        let t = tasks.iter().find(|t| t.id == "py-sum").unwrap();
        let wrong = check(t, "print(1)\n", &work("wrong"));
        assert_eq!(wrong.mistake(), Some("wrong output"));
        assert_eq!(wrong.score(t.cases.len()), (0, 3));
        let crash = check(t, "raise SystemExit(3)\n", &work("crash"));
        assert_eq!(crash.mistake(), Some("runtime error"));
        let never_reads = check(t, "print(5)\n", &work("partial"));
        assert_eq!(never_reads.score(3), (1, 3));
    }
}
