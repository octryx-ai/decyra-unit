# What a step can be (`steps:`)

Each step reads the result of the previous step. Use one operation per step with optional modifiers such as `into` or `onError`.

## `steps › a step`

The main key of a step says what it does.

```yaml
steps:
  - resource: enrich
  - set: {channel: web}
  - sql: {connection: db, query: 'SELECT …', result: first, into: stream}
  - calc: score
```

| Key | Type | Default | What it does | Example |
|---|---|---|---|---|
| `resource` | label or map | — | A resource of the library on the stream; its result is the stream. | `resource: enrich` |
| `calc` | label or map | — | As `resource`, for a calculation unit. | `calc: shop_score` |
| `calc_set` | map | — | The formula set of a calculation unit on the stream, with its `io`. | `calc_set: {set: shop_score, io: {include: io.yaml}}` |
| `formula` | name or list | — | A formula set of the library (name) or written here (entries); its record is merged into the stream. | `formula: [{total: stream.amount * 2}]` |
| `record` | formula | — | A formula that gives a record (e.g. a block call); its fields are merged. | `record: BLOCK("regions", RECORD("COUNTRY", stream.country))` |
| `merge` | step or list | — | Values of named steps merged into the stream. | `merge: [lookup]` |
| `if` | condition | — | A condition with `then` (and `elif`, `else`): the branch that holds. | `if: stream.amount > 100` |
| `switch` | formula | — | A value with `cases`: the steps of the case whose text equals it. | `switch: stream.channel` |
| `parallel` | list of lanes | — | Lanes at the same time, each from the current stream; their changes merged in lane order. | `parallel: [[publish: {…}], [sqs: {…}]]` |
| `lock` | map | — | Steps for one key at a time (a lease before, a release after). | `lock: {datasourceRef: state, key: '${stream.card}', ttlSeconds: 5, steps: […]}` |
| `<map operation>` | see below | — | `set`, `default`, `copy`, `rename`, `renameAll`, `keep`, `drop`, `dropEmpty`: one map on the stream. | `set: {source: app}` |
| `<block>` | map | — | Any block (`sql`, `profile_read`, `data`, `metric`, …) as written; `stream` in its settings is the stream here. Its value changes the stream only with `into`. | `profile_read: {…}` |

## `steps › map operations`

Change fields of the stream. Several in one step run in this fixed order: keep → copy → rename → renameAll → set → default → drop → dropEmpty.

```yaml
- copy: {AMOUNT: AMOUNT_ORIG}
  rename: {OLD_NAME: NEW_NAME}
  set: {source: '${stream.channel}'}
  drop: [tmp]
```

| Key | Type | Default | What it does | Example |
|---|---|---|---|---|
| `set` | map field → value | — | Sets fields; `${…}` reads values. | `set: {status: '${lookup.status}'}` |
| `default` | map field → value | — | Sets a field only where it is missing or blank. | `default: {currency: EUR}` |
| `copy` | map source → target | — | Copies a field; the source stays. | `copy: {AMOUNT: AMOUNT_ORIG}` |
| `rename` | map old → new | — | Renames fields (all sources read first, then written). | `rename: {source: channel}` |
| `renameAll` | map | — | Renames every field matching `match` to `to` (regex groups `$1`), optional `substring`, `case`. | `renameAll: {match: 'IN_(.*)', to: '$1'}` |
| `keep` | list | — | Keeps only these fields. | `keep: [id, amount]` |
| `drop` | list | — | Removes fields (also those set before in the same step). | `drop: [tmp, helper]` |
| `dropEmpty` | bool | false | Removes every field whose value is the empty text. | `dropEmpty: true` |

## `steps › modifiers`

Written beside the main key of a step.

```yaml
- sql: {connection: db, query: 'SELECT … WHERE id = $id', params: {id: '${stream.id}'}, result: first, count: n_rows}
  into: stream
  blank: skip
```

| Key | Type | Default | What it does | Example |
|---|---|---|---|---|
| `into` | `stream` or field | — | A block's value into the stream: `stream` merges its record, a field name sets that field. | `into: stream` |
| `blank` | `remove` or `skip` | write | `remove` (with `formula`/`record`): a blank result removes the field; `skip` (with `into: stream`): a blank field leaves the stream's field. | `blank: skip` |
| `local` | list | — | With `formula: [entries]`: these names are helpers and do not go into the stream. | `local: [tmp]` |
| `onError` | map | the run fails | `{steps: […]}`: steps when the block call fails; they read the failure as `error`. | `onError: {steps: [set: {lookup_failed: '1'}]}` |

## `steps › resource / calc`

A resource of the library on the stream. A resource that changes no stream (it only sends, publishes or holds) passes the stream on as it is, also blank.

```yaml
- resource: enrich
- resource: {use: enrich, as: second}
- resource: {use: send-advice, bind: {stream: advice}}
```

| Key | Type | Default | What it does | Example |
|---|---|---|---|---|
| `use` | label | — (required in the map form) | The resource's label. | `use: enrich` |
| `as` | name | — | A second use in one stream: its steps `<as>_…`, its result `<as>_<label>`. | `as: second` |
| `bind` | map name → step | — | A call on other steps (a side stream): the resource reads the bound steps; `stream` as value is the stream here. | `bind: {stream: advice}` |

## `steps › calc_set`

The formula set of a calculation unit on the stream: its inputs picked and renamed from the stream (the set reads them as `in`), its outputs merged back.

```yaml
- calc_set:
    set: nca_3d_shop_score
    io: {inputs: {include: inputs.yaml}, outputs: {include: outputs.yaml}}
```

| Key | Type | Default | What it does | Example |
|---|---|---|---|---|
| `set` | name | — (required) | The unit's formula set (`formula_sets:` of the library). | `set: shop_score` |
| `io` | map | — (required) | `inputs` and `outputs`: unit name → stream name (a list keeps the names). | `io: {inputs: {AMOUNT: amount}, outputs: [SCORE]}` |

## `steps › if`

A condition in the formula language, evaluated once on the stream before; then the steps of the branch that holds, and the stream as that branch left it.

```yaml
- if: stream.amount > 100
  then: [set: {large: '1'}]
  elif: [{stream.amount > 10: [set: {medium: '1'}]}]
  else: [set: {small: '1'}]
```

| Key | Type | Default | What it does | Example |
|---|---|---|---|---|
| `if` | condition | — (required) | The condition. | `if: stream.channel = "web"` |
| `then` | list of steps | — (required) | The steps when it holds. | `then: [set: {web: '1'}]` |
| `elif` | list of {condition: steps} | — | Further conditions in order. | `elif: [{stream.x = 2: […]}]` |
| `else` | list of steps | — | The steps when none holds. | `else: [set: {web: '0'}]` |

## `steps › switch`

A value in the formula language, evaluated once; then the steps of the case whose text equals it.

```yaml
- switch: stream.channel
  cases:
    "01": [resource: parse-app]
    "02": [resource: parse-browser]
  else: [set: {channel_known: '0'}]
```

| Key | Type | Default | What it does | Example |
|---|---|---|---|---|
| `switch` | formula | — (required) | The value. | `switch: stream.channel` |
| `cases` | map text → steps | — (required) | The steps per value. | `cases: {"01": [resource: parse-app]}` |
| `else` | list of steps | — | The steps when no case matches. | `else: [set: {known: '0'}]` |

## `steps › parallel`

Lanes that run at the same time, each from the stream at this point; the step after waits for all. One lane that changes the stream gives the next stream; with more, what a lane writes with map operations or `into: <field>` is laid over the lane that changes it otherwise (a resource, a formula set, `into: stream`: at most one such lane). Two lanes writing the same field are a load error naming both lanes and the field.

```yaml
- profile_read: {…}
  into: stream
- parallel:
    - [publish: {…}]
    - [publish: {…}]
    - [sqs: {…}]
```

| Key | Type | Default | What it does | Example |
|---|---|---|---|---|
| `parallel` | list of lanes | — (required) | Each lane a list of steps or one step. | `parallel: [[set: {a: '1'}], [resource: tagger]]` |

## `steps › lock`

The steps for one key at a time across all processors: a lease before, a release after (also when a step inside fails).

```yaml
- lock:
    datasourceRef: state
    key: '${stream.card}'
    ttlSeconds: 5
    waitMillis: 200
    steps: [resource: update-card]
```

| Key | Type | Default | What it does | Example |
|---|---|---|---|---|
| `datasourceRef` | store | — (required) | The store that holds the leases. | `datasourceRef: state` |
| `key` | template | — (required) | The key, as the stream is at the lock. | `key: '${stream.card}'` |
| `ttlSeconds` | number | — (required) | How long a lease holds if it is not released. | `ttlSeconds: 5` |
| `waitMillis` | number | 0 (one try) | How long to wait for a lease held by another run. | `waitMillis: 200` |
| `retryMillis` | number | 50 | The pause between tries while waiting. | `retryMillis: 20` |
| `if` | condition | — | Only when it holds is the lease taken; the steps run in any case. | `if: stream.card != ()` |
| `onLeaseError` | `fail` or `skip` | fail | A lease that cannot be had: the run fails, or the steps run without it. | `onLeaseError: skip` |
| `steps` | list of steps | — (required) | The steps under the lock. | `steps: [resource: update-card]` |
