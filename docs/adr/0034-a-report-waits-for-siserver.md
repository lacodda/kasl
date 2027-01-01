# ADR 0034: A report waits for SiServer, and a refusal ends the trying

- Status: accepted
- Date: 2027-01-01

## Context

SiServer is inside the company's network and a laptop often is not. `kasl report --send` with the VPN off failed with `400 Bad Request`, a status nobody had sent, or asked for the password three times and called it wrong. The report then went when its author remembered it. The next morning's toast reminded them, and had nothing to add.

Trying again later is easy. Doing it with nobody at the terminal is where the harm is: a password SiServer stopped accepting would be offered every few minutes, to a directory that locks an account after a handful of wrong ones; and a hotel's network answers `200` to any address, the corporate one included.

## Decision

**A report SiServer could not be reached for waits, and the watcher sends it.** What is kept is which report it is, a day or a month, and not the form. It is put together when it goes, so what was corrected meanwhile is what arrives, and a day that has lost its tasks since is not sent. The command still fails with exit code 1, because nothing was sent.

**Only the network is waited for.** No answer, and the `502`, `503` and `504` of a gateway, are tried again every five minutes. Any other answer is SiServer's own: a refused password, a `422`, or a `500`, which some sign-in services give to a wrong password. The report is then held for a person, who is told once, with the command that sends it. A stored password is offered once.

**SiServer is recognised before anything is given to it.** Before a report goes by itself kasl asks for this year's rest days, in the session it has. The answer has to be JSON. A page is somebody else's, and gets neither the password nor the report.

**The month goes after its days.** The monthly report is a date: SiServer adds up what it has. It waits for as long as a day of that month does.

**Somebody hears of it.** A toast says that a waiting report has gone, that one needs a person, or, after half an hour at the desk, that SiServer is still out of reach. They belong to `notifications.report_unsent`, with the reminder they stand in for.

**It can be taken back.** `kasl report --withdraw` keeps a waiting report here. Something that goes by itself needs a way to say no.

## Consequences

- An answer lost on its way back means the report is sent twice. SiServer takes a repeated day as the day's report; sending one again has always been how it is corrected.
- With no watcher running nothing goes by itself. The next report sent by hand takes the waiting ones along, the held ones too: somebody is there, and SiServer has just accepted a password.
- Plugins that hear `report_ready` are not queued for. Each had the day when it was sent, and what it does with one it could not deliver is its own.
