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

  @doc "The reasons to doubt an observation that the page has not already given."
  @spec own_doubts(Native.observation(), [Native.doubt()]) :: [Native.doubt()]
  def own_doubts(observation, shared_doubts), do: observation.doubts -- shared_doubts

  defp sections(intents) do
    for {id, standings} <- @sections,
        found = Enum.filter(intents, &(&1.standing in standings)),
        found != [],
        do: {id, found}
  end

  # A reason that applies to every check is said once for the page. One check
  # shares nothing.
  defp shared_doubts([first, _second | _] = observations) do
    Enum.filter(first.doubts, fn doubt -> Enum.all?(observations, &(doubt in &1.doubts)) end)
  end

  defp shared_doubts(_observations), do: []
end
