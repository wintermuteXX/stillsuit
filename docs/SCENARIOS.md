# Test scenarios

A scenario sets up a situation on the local private server, uploads your code, runs a number of ticks, watches
checks and saves a report. Run one, change your code, run it again and compare: did it get better or worse?

In the app this is the Scenarios tab ([user guide](GUIDE.md#scenarios)); on the command line it is
`stillsuit scenario` ([CLI.md](CLI.md)). Scenarios need a profile with a local server and a code folder.

## A scenario

```toml
name = "smoke"
ticks = 60

[[check]]
name = "code errors"
errors = true
expect = "== 0"
```

Every option is explained in the comment at the top of
[crates/core/src/scenario.rs](../crates/core/src/scenario.rs). The examples in [scenarios/](../scenarios) are a good
start; this copies them into the config folder for editing:

```bash
stillsuit scenario init
```

## Running and comparing

```bash
stillsuit scenario run smoke
```

```bash
stillsuit scenario report smoke
```

Change your code, run it again, then compare the last two runs:

```bash
stillsuit scenario compare smoke
```

Benchmarks are related: they run open-source bots against your code on a separate server and keep highscores
(`stillsuit bench`, the Highscores tab).
