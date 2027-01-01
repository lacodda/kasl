# ADR 0035: The MCP server speaks through the line's crate, and answers by the program installed

- Status: accepted
- Date: 2027-01-01
- Extends: [0008](0008-mcp-reads-the-json-documents.md)

## Context

`kasl mcp` spoke the protocol by itself: one revision of it, a hand-written reader of arguments, a loop of its own. The line's other tools do the same work through one crate, `lacodda-mcp`, which has since learnt the newer revisions and holds a call to the very schema its tool was listed with.

A server also lives as long as the conversation that started it. Left open, that is days, and an upgrade of kasl puts a new program on the disk under it, and a new schema into the database. The old one went on reading that database by the queries it was built with.

## Decision

**The protocol is `lacodda-mcp`'s.** What stays here is the tools, what each reads, and the words. The tools, their arguments and their documents are the ones they were.

**A call is answered by the program installed when it comes.** The server remembers the file it was started from: its place, its length and when it was written. Once another file lies there, a call is handed to it: started as `kasl mcp`, given the opening, the one call and the end of the input, and its answer is passed on. A process a call; nothing is kept alive, and the next upgrade needs nothing either.

**The old program never answers instead of the new one.** One that does not start is tried for a second and a half, since it may be on its way to its place, and then the call is refused in words the model can act on. Where the file was only taken away, the server goes on as it was.

## Consequences

- A line that is not JSON is answered with a parse error, as JSON-RPC has it; kasl used to pass over it in silence.
- A client keeps the list of tools it was given: a new one is seen once the server is started again.
- A server started before this version cannot be told of it. Restarting the assistant's session once after the upgrade is enough.
- The handover is a copy of rigger's (its ADR 0021), written so that both can drop theirs once the crate has it.
