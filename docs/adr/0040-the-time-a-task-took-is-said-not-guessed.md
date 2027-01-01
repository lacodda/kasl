# ADR 0040: The time a task took is said, not guessed

- Status: accepted
- Date: 2027-01-01

## Context

kasl knows to the minute how long a day was and not what its hours were for. The question it is asked most after "how long" is "on what": a plan for a task is worth little without the fact beside it.

The fact could be worked out. The report for SiServer already shares a day's intervals out among its tasks, because its form asks for it. Shown to the person who lived the day, the same arithmetic would be a number that looks measured and is not.

## Decision

**Both times are what somebody said.** `task add` and `task edit` take `--estimate` and `--spent`, an assistant's tools take the same, and `kasl end` asks once about a task that was estimated and has no time yet. Whoever estimates nothing is asked nothing.

**The estimate is of the task, the time spent is of a day.** A task is a chain of daily rows. Each row keeps its own `spent_minutes`, so a day's report never changes because of a later one, and the sum over the chain is held to the plan. The estimate is copied onto each new row where the row is written, in the `INSERT` itself: a row comes from `--continues`, from `task find` and from the inbox, and the one that forgot would lose the plan.

**The report shows the rest as the rest.** Under the tasks it lists what took how long, the time away that counts as work among it, and the hours "not said".

**An import says it by itself.** An entry of a time tracker has a length, and that is somebody's word too.

**A bare number and a day are refused.** 90 may be hours or minutes, and `1d` is eight hours to one tracker and twenty-four to another.

## Consequences

- The two times are in a task's JSON document, and a plugin handed the day gets them. Neither the team server nor SiServer is sent them: what those two collect was agreed to without it.
- If kasl ever attributes hours by itself, what was said stays apart from what was worked out.
