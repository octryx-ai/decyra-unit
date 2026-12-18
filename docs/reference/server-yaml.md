# Server and stream configuration

Use `${setting:name}` and `${secret:name}` for external values.

## `server.yaml`

What the solution runs on: its stores, named data, lists, models and rule sets, plugins, metric families, limits, how the request port speaks HTTP, the tenant field and which streams run on which role. The file marks the folder as a solution in the project form.

```yaml
server: payments
title: Card payments
task: Scores card payments before authorisation.
roles: {scoring: [authorize, refund], ops: [feed]}
stores:
  lists: {type: lists, dir: lists}
  profiles: {type: memory}
limits: {budget_ms: 300, after_response_ms: 2000, step_ms: 100}
tenants: {field: tenant}
settings: {queue-url: "address of the queue"}
shared: [../../common]
```

| Key | Type | Default | What it does |
|---|---|---|---|
| `server` | text | — (required) | Name of the solution. |
| `title` | text | — | Title for people. |
| `task` | text | — | One sentence: what the server is for. Display only; not compiled, bundle and digest stay the same. |
| `roles` | map role → list of streams | — | Which streams run on which role; `decyra compile <out> --role <role>` compiles only that role's streams. |
| `stores` | map name → datasource settings, or text | — | Each a `kind: Datasource` (the settings as its `spec`, e.g. `{type: memory}`). A text names the shared store of that name under `stores:` of a library. |
| `lists` | list | — | Each a `kind: ListUse` (the entry as its spec, e.g. `{name: blocked_cards, source: lists}`). |
| `data` | map name → file | — | Named JSON or YAML files of the solution; a step reads one with `- data: <name>`. |
| `models` | map name → file pattern | — | Named models, for the overview and "used by". |
| `rules` | map name → `{rules: file}` | — | Named rule sets (JSON or YAML); a step runs one with `- rules: {set: <name>, …}`. |
| `plugins` | map | — | Each a `kind: Plugin`. |
| `metrics` | map | — | Metric families (`kind: Metrics`). |
| `limits` | map | — | Time limits of every stream that does not set its own (`limits`). |
| `http` | map | plain HTTP | How the request port speaks HTTP (`http`): TLS, keep-alive, HTTP/2, a limit. |
| `tenants` | map | — | The tenant field of every HTTP input (`tenants`). |
| `shared` | list of folders | — | Shared folders, relative to this solution: their `library/` and `streams/` belong to the solution; a server lists only the folders it uses. |
| `settings` | map name → purpose | — | When given, every `${setting:…}` of the solution must be listed (`missing-ref`): the inventory for the deployment. |
| `secrets` | map name → purpose | — | As `settings`, for every `${secret:…}`. |
| `scaling` | map | — | How the server scales (e.g. `{replicas: 2, how: …}`). Display only; not compiled. |

## `server.yaml › limits`

Time limits for every stream that does not set its own.

```yaml
limits: {budget_ms: 300, after_response_ms: 2000, step_ms: 100}
```

| Key | Type | Default | What it does |
|---|---|---|---|
| `budget_ms` | integer (ms) | — | The stream's budget: the pipeline's `timeoutMs`. |
| `after_response_ms` | integer (ms) | — | Time for the part after the response: the pipeline's `backgroundTimeoutMs`. |
| `step_ms` | integer (ms) | — | Time of one step: the pipeline's `defaults.timeoutMs`. |

## `server.yaml › http`

How the request port speaks HTTP; becomes the bundle's `kind: Listener` and applies to the request port of every process that loads the bundle, in every role. Without `http` the port speaks plain HTTP with keep-alive and HTTP/2, no limit.

```yaml
http:
  port: 8080
  admin_port: 9090
  tls: {cert: "${setting:tls-cert}", key: "${secret:tls-key}"}
  keep_alive: {enabled: true, idle_s: 60}
  http2: true
  max_parallel: 200
```

| Key | Type | Default | What it does |
|---|---|---|---|
| `tls` | map | no TLS | TLS and client certificates (`http › tls`). |
| `keep_alive` | map | on, no idle limit | HTTP/1.1 keep-alive (`http › keep_alive`). |
| `http2` | boolean | true | `false` allows HTTP/1.1 only. |
| `max_parallel` | integer ≥ 1 | no limit | At most so many requests to entrypoints are in work at once; each further one gets its entrypoint's fallback answer at once (503 without one), and nothing of its pipeline runs. |
| `port` | integer 1–65535 | `DECYRA_LISTEN`, else 8080 | The request port (all interfaces) when the environment sets no `DECYRA_LISTEN`; read at start, a change applies at the next start. A process that pulls its bundle has none at start: the environment. |
| `admin_port` | integer 1–65535 | `DECYRA_ADMIN_LISTEN`, else the request port | A port of its own for the admin endpoints when the environment sets no `DECYRA_ADMIN_LISTEN`; as `port`. |

## `server.yaml › http › tls`

TLS on the request port. The PEM never stands in the solution: values are `${secret:…}` or `${setting:…}`, the key always a secret.

```yaml
tls: {cert: "${setting:tls-cert}", key: "${secret:tls-key}", client_ca: "${setting:client-ca}", client_auth: required}
```

| Key | Type | Default | What it does |
|---|---|---|---|
| `cert` | `${secret:…}` or `${setting:…}` | — | Certificate chain as PEM, leaf first. |
| `key` | `${secret:…}` | — | Private key as PEM. |
| `client_ca` | `${secret:…}` or `${setting:…}` | — | CA certificates as PEM; turns on client certificates (mTLS). The pipeline sees a checked client certificate as `meta.auth.client`. |
| `client_auth` | `required` or `optional` | required | `required` refuses a connection without a valid client certificate; `optional` serves it too but checks a certificate shown. Needs `client_ca`. |

## `server.yaml › http › keep_alive`

HTTP/1.1 keep-alive of the request port.

```yaml
keep_alive: {enabled: true, idle_s: 60}
```

| Key | Type | Default | What it does |
|---|---|---|---|
| `enabled` | boolean | true | `false` closes every HTTP/1.1 connection after its answer (`Connection: close`). |
| `idle_s` | integer ≥ 1 (s) | no limit | Closes an HTTP/1.1 connection that waits so long for its next request (only with `enabled: true`). |

## `server.yaml › tenants`

The tenant of a request.

```yaml
tenants: {field: tenant}
```

| Key | Type | Default | What it does |
|---|---|---|---|
| `field` | text (dot path) | — | The payload field that names the tenant (`tenantField` of every HTTP input; becomes `meta.tenant`). |

## `streams/<name>.yaml`

One stream per file: its input, its pipeline and its output. Several streams in one file: `streams: {score-stored: {input, pipeline, output}, score-live: {…}}`, each entry with the same keys.

```yaml
stream: authorize
title: Authorise a payment
channel: Authorisation
input:
  http: POST /authorize
  budget_ms: 300
pipeline:
  steps:
    - resource: enrich
    - calc: score
output:
  sync_response: {body: "${stream}"}
```

| Key | Type | Default | What it does |
|---|---|---|---|
| `stream` | text | the file name | Name of the stream. |
| `title` | text | — | Title for people. |
| `channel` | text | — | The business area the stream belongs to. Display only; not compiled, bundle and digest stay the same. |
| `input` | map | — (required) | Where the stream's events come from (`input`). |
| `pipeline` | map | — | What the stream does (`pipeline`). |
| `output` | map | — | The answer and the part after it (`output`). |

## `stream › input`

Exactly one trigger (`http`, `queue`, `cron`, `feed`, `via`, `run`) and the settings of the input.

```yaml
input:
  http: POST /authorize
  contract: {fields: {card: {type: text, required: true}}}
  budget_ms: 300
  fallback: {status: 200, body: {decision: review}, on_invalid_input: true}
```

| Key | Type | Default | What it does |
|---|---|---|---|
| `http` | `"METHOD /path"`, a map, or a list | — | An HTTP entrypoint; a list gives one entrypoint per entry (`<stream>`, `<stream>-2`, …) with the same pipeline. |
| `queue` | map | — | A queue input (`type`, default `sqs`, with the module's settings). |
| `cron` | text or map | — | A schedule (`"* * * * *"` or `{schedule, lockRef, tenants, …}`). |
| `feed` | map `{http, by, streams, else}` | — | An HTTP input that runs another stream chosen by a payload field; a feed has no processors of its own. |
| `via` | text (stream) | — | No input of its own: reached only through `route` or `runs` of another stream. |
| `run` | `true` | — | No input of its own: runs only by hand (`/_decyra/run/<stream>`, test tools). |
| `contract` | map or text (stream) | — | The input contract (`fields`, `unknown`); a text: as that stream's. |
| `schema` | file | — | A JSON Schema the input must match (`inputSchema`). |
| `tenant_field` | text (dot path) | `tenants.field` | The payload field naming the tenant, for this input. |
| `budget_ms` | integer (ms) | `limits.budget_ms` | The stream's budget for this input. |
| `fallback` | map or text (stream) | — | HTTP: the answer when the pipeline fails or misses its deadline (`fallback`); a text: as that stream's. |
| `status` | integer | — | HTTP: the status of every answer, whatever the pipeline says (e.g. 202). |
| `empty_body` | boolean | false | HTTP: successful answers carry no body (e.g. 202 for an accepted event); the status stays. |
| `server_timing` | boolean | false | HTTP: answer with a `Server-Timing` header (total, each node before the response, trace id). |
| `route` | map `{by, streams}` | — | Streams chosen by a payload field (e.g. a message kind); other events run this stream. |
| `tenant_streams` | map tenant → stream | — | Streams that replace this one for one tenant. |
| `runs` | text (stream) | — | Runs the processors of another stream instead of its own. |
| `background` | map | — | HTTP and feed: an own pool for the part after the response (`background`). |
| `names` | map | — | HTTP, queue and feed: rename the event's keys when it is taken in (`names`). |
| `set` | map | — | Constants added to the event after `names`; they override. |

## `stream › input › names`

Renames the event's top-level keys before the contract, the schema, the tenant field and `route` read them.

```yaml
names: {prefix: IDVAR_, case: upper, keep_json: [acceptLanguage], drop: [dsURL], flatten: true, drop_null: true}
```

| Key | Type | Default | What it does |
|---|---|---|---|
| `prefix` | text | "" | Put before every key. |
| `case` | `upper`, `lower` or `as_is` | as_is | The case of a renamed key. |
| `keep_json` | list of keys | [] | Keys (as they arrive) whose value is always text: objects, arrays, numbers and booleans as compact JSON. |
| `drop` | list of keys | [] | Keys (as they arrive) removed from the event. |
| `flatten` | boolean | false | Nested objects become keys of their own, one per leaf (`order.itemId` → `F_ORDER_ITEMID`). |
| `separator` | text | "_" | What joins a parent's name and its child's key with `flatten`. |
| `drop_null` | boolean | false | Keys with JSON `null` are removed (top level and flattened leaves), so a null is a missing field. |

## `stream › input › background`

HTTP and feed: own places for the part after the response. Only when all `workers + queue` places are taken does a request get the fallback answer (503 without one).

```yaml
background: {workers: 4, queue: 500}
```

| Key | Type | Default | What it does |
|---|---|---|---|
| `workers` | integer | — | At most so many run at once. |
| `queue` | integer | — | Up to so many more wait in memory for a worker of this input. |

## `stream › input › feed`

An HTTP input that hands each event to the stream its field names.

```yaml
feed: {http: "POST /feed", by: kind, streams: {refund: refund}, else: authorize}
```

| Key | Type | Default | What it does |
|---|---|---|---|
| `http` | `"METHOD /path"` | — (required) | The route of the feed. |
| `by` | text (field) | — (required) | The payload field that chooses the stream. |
| `streams` | map value → stream | {} | The stream for each value of the field. |
| `else` | text (stream) | — (required) | The stream for every other value. |

## `stream › input › fallback`

HTTP: the answer when the pipeline fails or misses its deadline (instead of 500/504), and when the port's `max_parallel` or the input's `background` places are taken; the detail goes to log and trace.

```yaml
fallback: {status: 200, body: {decision: review}, on_invalid_input: true}
```

| Key | Type | Default | What it does |
|---|---|---|---|
| `status` | integer | — | The status of the fallback answer. |
| `body` | any | — | The body (a template over `event` and `meta`). |
| `script` | file (`.rhai`) | — | Instead of `body`: a script that returns the whole body. |
| `on_invalid_input` | boolean | — | Also answer this way when the input is not JSON or breaks the input contract (instead of 400). |

## `stream › pipeline`

What the stream does: `steps` (operations on the stream) or `processors` (named steps), not both.

```yaml
pipeline:
  steps:
    - resource: enrich
    - if: stream.amount > 1000
      then: [set: {large: "1"}]
```

| Key | Type | Default | What it does |
|---|---|---|---|
| `processors` | list | — | Named steps: resources, branches, scripts, blocks. |
| `steps` | list | — | Operations on the stream, in order (see the authoring docs, `steps:`). |
| `defaults` | map | — | Defaults of every step (`timeoutMs`, `onError`). |
| `replace_gauges` | list | — | Declared gauge families each successful run replaces: afterwards they hold exactly the series the run wrote. |

## `stream › output`

The answer and what runs after it.

```yaml
output:
  sync_response: {body: decision}
  after_response:
    - script: scripts/audit.rhai
  after_response_ms: 2000
```

| Key | Type | Default | What it does |
|---|---|---|---|
| `sync_response` | map | — | The answer (`output › sync_response`). |
| `after_response` | list | — | Processors that run after the answer is sent. |
| `after_response_ms` | integer (ms) | `limits.after_response_ms` | Time for the part after the answer. |

## `stream › output › sync_response`

The answer of the request.

```yaml
sync_response: {status: 200, body: "${stream}"}
```

| Key | Type | Default | What it does |
|---|---|---|---|
| `name` | text | — | Name of the respond step. |
| `status` | integer | — | The HTTP status. |
| `body` | any | — | One field as the whole answer, or a template. |
