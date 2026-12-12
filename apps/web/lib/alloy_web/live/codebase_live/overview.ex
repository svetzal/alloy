defmodule AlloyWeb.CodebaseLive.Overview do
  @moduledoc """
  Arranges what the graph library returned for one codebase into the parts of
  the codebase page.

  It sorts and counts by the fields it is given and decides nothing. How an
  intent stands, and whether its check can be relied on, is worked out in
  `crates/alloy-graph`.
  """

  alias Alloy.Graph.Native

  @sections [
    {:not_held, [:not_held, :drifted]},
    {:intent_changed, [:intent_changed]},
    {:could_not_tell, [:undetermined]},
    {:held, [:held, :held_unrecorded]},
    {:not_checked, [:not_checked, :no_record]},
    {:does_not_apply, [:does_not_apply]},
    {:set_aside, [:declined, :deferred]}
  ]

  @type section_id ::
          :not_held
          | :intent_changed
          | :could_not_tell
          | :held
          | :not_checked
          | :does_not_apply
          | :set_aside

  @type t :: %{
          total: non_neg_integer(),
          sections: [{section_id(), [Native.intent()]}],
          decisions: %{atom() => pos_integer()},
          checks: %{
            total: non_neg_integer(),
            in_doubt: non_neg_integer(),
            latest: String.t() | nil
          },
          shared_doubts: [Native.doubt()]
        }

  @typedoc """
  The intents with neither a decision nor a check. `groups` has them by why
  nothing is recorded, and then by category, in the order they came.
  """
  @type without_record :: %{
          total: non_neg_integer(),
          no_check: non_neg_integer(),
          no_result: non_neg_integer(),
          groups: [
            {:no_check | :no_result, [{String.t() | nil, [Native.without_record()]}]}
          ]
        }

  @doc "Every section a codebase can have, in the order the page shows them."
  @spec section_ids() :: [section_id()]
  def section_ids, do: Keyword.keys(@sections)

  @doc "Arranges the intents of a codebase. Sections with no intent are left out."
  @spec build([Native.intent()]) :: t()
  def build(intents) do
    observations = for %{observation: %{} = observation} <- intents, do: observation

    %{
      total: length(intents),
      sections: sections(intents),
      decisions: Enum.frequencies_by(intents, & &1.decision.choice),
      checks: %{
        total: length(observations),
        in_doubt: Enum.count(observations, &(not &1.trusted)),
        latest:
          observations |> Enum.map(& &1.at) |> Enum.reject(&is_nil/1) |> Enum.max(fn -> nil end)
      },
      shared_doubts: shared_doubts(observations)
    }
  end

  @doc """
  Counts and groups the intents that nothing is recorded about. The graph
  library has already put them in order.
  """
  @spec without_record([Native.without_record()]) :: without_record()
  def without_record(intents) do
    %{
      total: length(intents),
      no_check: Enum.count(intents, &(&1.why == :no_check)),
      no_result: Enum.count(intents, &(&1.why == :no_result)),
      groups:
        for {why, found} <- chunk_by_field(intents, :why) do
          {why, chunk_by_field(found, :category)}
        end
    }
  end

  @doc "The reasons to doubt an observation that the page has not already given."
  @spec own_doubts(Native.observation(), [Native.doubt()]) :: [Native.doubt()]
  def own_doubts(observation, shared_doubts), do: observation.doubts -- shared_doubts

  defp sections(intents) do
    for {id, standings} <- @sections,
        found = Enum.filter(intents, &(&1.standing in standings)),
        found != [],
        do: {id, found}
  end

  defp chunk_by_field(intents, field) do
    for [first | _] = chunk <- Enum.chunk_by(intents, &Map.fetch!(&1, field)),
        do: {Map.fetch!(first, field), chunk}
  end

  # A reason that applies to every check is said once for the page. One check
  # shares nothing.
  defp shared_doubts([first, _second | _] = observations) do
    Enum.filter(first.doubts, fn doubt -> Enum.all?(observations, &(doubt in &1.doubts)) end)
  end

  defp shared_doubts(_observations), do: []
end
