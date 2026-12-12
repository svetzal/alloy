defmodule Alloy.Graph.Native do
  @moduledoc """
  Calls the graph library, `crates/alloy-graph`, from Elixir.

  The library reads a catalogue of intents and the records a repository keeps
  in its `.intent` folder, and works out how each intent stands in that
  codebase. What it returns is ready to show. Do not work a standing out again
  in Elixir: `crates/alloy-graph` is the one place for those rules.

  Compiling this module compiles `native/alloy_graph_nif`, so it needs a Rust
  toolchain. Reading where a checkout stands in its history needs `git`
  wherever the app runs.
  """
  @behaviour Alloy.Graph

  use Rustler, otp_app: :alloy, crate: "alloy_graph_nif"

  # Rustler watches the crates. The versions they are built with and the build
  # profile are in the workspace files.
  @workspace Path.expand("../../../../..", __DIR__)
  @external_resource Path.join(@workspace, "Cargo.toml")
  @external_resource Path.join(@workspace, "Cargo.lock")

  @typedoc """
  One codebase and how each intent stands in it.

  `intents` has only those with a decision or an observation. `without_record`
  has the others that apply to the codebase, by `why`, then category, then
  title. It is `{:error, reason}`, with the reason in plain words, when the
  library cannot tell what the codebase is written in, because then nothing says
  which intents are for it.
  """
  @type codebase :: %{
          name: String.t(),
          description: String.t() | nil,
          revision: revision() | nil,
          intents: [intent()],
          without_record: {:ok, [without_record()]} | {:error, String.t()},
          unreadable_catalogue_records: [String.t()]
        }

  @typedoc """
  Where a checkout stood. `uncommitted` is true when it had changes after
  `commit` that were not yet committed.
  """
  @type revision :: %{commit: String.t(), uncommitted: boolean()}

  @typedoc """
  An intent the codebase has a decision or an observation about.

  `known` is false when the catalogue does not have the intent. Its title is
  then its key, and what it asks is empty. `own` is what the codebase states for
  itself beside the shared intent. The reason for a decision against an intent
  is one of its own expectations. `sentence` says how the intent stands.
  """
  @type intent :: %{
          key: String.t(),
          title: String.t(),
          known: boolean(),
          capability: String.t() | nil,
          strategy: String.t() | nil,
          threats: [String.t()],
          expectations: [String.t()],
          tradeoffs: [String.t()],
          own: own_terms(),
          decision: decision(),
          standing: standing(),
          group: group(),
          sentence: String.t(),
          observation: observation() | nil
        }

  @typedoc """
  An intent that applies to the codebase and that nothing is recorded about:
  nobody decided about it, and nothing was found.

  `why` is `:no_check` when the catalogue has no check of it for this codebase,
  and `:no_result` when it has one and no result of it is recorded.
  """
  @type without_record :: %{
          key: String.t(),
          title: String.t(),
          category: String.t() | nil,
          why: :no_check | :no_result
        }

  @typedoc "What a codebase states for itself. No `paths` means everywhere."
  @type own_terms :: %{
          strategy: String.t() | nil,
          threats: [String.t()],
          expectations: [String.t()],
          tradeoffs: [String.t()],
          paths: [String.t()]
        }

  @typedoc "What the codebase decided. `on` is an ISO 8601 date."
  @type decision :: %{
          choice: :adopted | :declined | :deferred | :none,
          by: String.t() | nil,
          on: String.t() | nil,
          sentence: String.t() | nil
        }

  @typedoc "How an intent stands in the codebase."
  @type standing ::
          :intent_changed
          | :drifted
          | :not_held
          | :held_unrecorded
          | :undetermined
          | :held
          | :not_checked
          | :deferred
          | :declined
          | :does_not_apply
          | :no_record

  @typedoc "The group a standing belongs to. Intents are in this order."
  @type group :: :needs_attention | :held | :planned | :set_aside | :does_not_apply

  @typedoc """
  What was found the last time someone or something looked.

  `at` is an ISO 8601 date and time in UTC. `trusted` is false when there is a
  reason in `doubts` not to rely on what was found. `findings` has at most the
  first 20 of `findings_total`.
  """
  @type observation :: %{
          outcome: :held | :not_held | :undetermined | :does_not_apply | nil,
          at: String.t() | nil,
          verifier: String.t() | nil,
          verifier_version: String.t() | nil,
          revision: revision() | nil,
          note: String.t() | nil,
          trusted: boolean(),
          doubts: [doubt()],
          measures: [measure()],
          findings_total: non_neg_integer(),
          findings: [finding()]
        }

  @typedoc "A reason not to rely on what was found, and the reason in a sentence."
  @type doubt :: %{
          reason: :intent_changed | :older_check_code | :uncommitted_catalogue,
          sentence: String.t()
        }

  @typedoc """
  Something that was counted. A number that is not a whole number is a string,
  as it was recorded.
  """
  @type measure :: %{name: String.t(), value: non_neg_integer() | boolean() | String.t()}

  @typedoc "A place an observation points at."
  @type finding :: %{
          kind: String.t(),
          value: String.t() | nil,
          path: String.t() | nil,
          line: non_neg_integer() | nil,
          detail: String.t() | nil
        }

  @doc """
  Reads how each intent of the catalogue at `catalogue_dir` stands in the
  repository at `repository_dir`.

  The two are folders on this machine. Nothing is written, and nothing is kept
  between calls.

  Returns `{:error, reason}`, with the reason in plain words, when a folder is
  missing, when the repository has no records or has records that cannot be read,
  and when the catalogue has no intent that can be read. One catalogue record
  that cannot be read is not an error: it is named in
  `unreadable_catalogue_records`. Not being able to tell which intents have no
  record is not an error either: the reason is in `without_record`.
  """
  @impl Alloy.Graph
  @spec read_codebase(catalogue_dir :: String.t(), repository_dir :: String.t()) ::
          {:ok, codebase()} | {:error, String.t()}
  def read_codebase(catalogue_dir, repository_dir) do
    # The library runs git. The Erlang VM ignores SIGCHLD, and then the library
    # cannot learn how git ended: it waits for ever on macOS. Erlang starts its
    # own programs from a separate process, so this does not affect ports.
    :ok = :os.set_signal(:sigchld, :default)
    read_codebase_nif(catalogue_dir, repository_dir)
  end

  @doc false
  @spec read_codebase_nif(String.t(), String.t()) :: {:ok, codebase()} | {:error, String.t()}
  def read_codebase_nif(_catalogue_dir, _repository_dir),
    do: :erlang.nif_error(:nif_not_loaded)
end
