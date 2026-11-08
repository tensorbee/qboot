# General compiler checks after standalone guard qualification

This is an implementation proposal, not a selected runtime, approved installation
or completed backend. The operator's disposable-copy/read-only-tools/local-service
policy is settled. No new permission is inferred from this note.

The current native Python adapter deliberately prevents subprocess creation.
Compilers and test frameworks often need child processes, so connecting the legacy
host runner to feature execution would bypass that policy. A useful next backend
should own the entire execution lifetime, including descendants that change their
session or outlive the initiating command.

Docker is one candidate to investigate. Its documented container interface offers
private PID namespaces, an init process, explicit image selection, read-only root
filesystems, resource limits and a prohibition on implicit pulls. Those settings
are available mechanisms; they are not evidence that a particular installed daemon
enforces qboot's contract. [Docker container reference](https://docs.docker.com/reference/cli/docker/container/run/).

Daemon control belongs exclusively to trusted application code. Docker documents
that its control interface can arrange unrestricted host mounts. Never supply the
socket, credentials, host filesystem or model-controlled container options to a
check. Rootless operation reduces privileges but is a separate installed-host
property to inspect and qualify. [Engine security](https://docs.docker.com/engine/security/),
[rootless mode](https://docs.docker.com/engine/security/rootless/).

## First bounded implementation and its proof obligations

1. Require a separately selected, inspected local runtime and exact already-present
   image. Bind daemon identity, platform, image content, compiler/dependency
   inventory and the reviewed execution policy. Refuse implicit pulls, dependency
   downloads, builds and new services. Runtime preparation needs its own concrete
   preview and operator action.
2. Start with no external network. Docker's `none` network exposes only the
   container's own loopback; it does not grant an existing host-local service.
   Do not substitute host networking. A later exact service relay needs its own
   trusted implementation and enforcement probes. [None network driver](https://docs.docker.com/engine/network/drivers/none/).
3. Stage only explicitly inspected files into an owned disposable workspace.
   Present frozen tests, checkers and tool inputs read-only; allow writes only to
   declared candidate/build/scratch destinations. Copy no live project tree or
   `.git` directory. Bound the collected outputs and verify their full population,
   types, modes and hashes before considering publication.
4. Use an unprivileged identity, dropped capabilities and verified process, memory,
   CPU, output, storage and wall-time bounds. Docker has no resource bounds by
   default, and host support matters; requested configuration must be checked
   against effective enforcement. [Resource constraints](https://docs.docker.com/engine/containers/resource_constraints/).
5. Retain an application-owned container identity before project code starts.
   Cancellation, timeout, crash and application restart must find and stop only
   that owned execution. Test detached descendants, an abandoned client connection,
   partial startup and cleanup failure. A successful parent exit alone is not a
   verified complete check.
6. Reuse exact raw capture and strict subject/classification admission. Add owned
   canaries for outside reads/writes, frozen input writes, internet, control sockets,
   process escape and ineffective limits. Mutate each actual enforcement boundary
   and require the independent oracle to fail. Unsupported configuration stops.

Keep this separate from assurance semantics and plan authority. Even a qualified
backend cannot decide which guard applies, validate a fixture's expected outcome
or approve a feature. Initially a no-service compiler case is enough to exercise
the process-tree boundary; it is not the stopped SMTP pilot or whole-feature Qwen
qualification. No containers, images, volumes or runtime settings were changed by
this research.
