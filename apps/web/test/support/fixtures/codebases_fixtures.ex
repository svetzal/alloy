defmodule Alloy.CodebasesFixtures do
  @moduledoc """
  What the graph library returns for a codebase, in the shape of
  `Alloy.Graph.Native.codebase/0`. Override only what a test is about.
  """

  def codebase(intents, attrs \\ %{}) do
    Map.merge(
      %{
        name: "Ledger",
        description: "Keeps the books.",
        revision: %{commit: "1111111aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", uncommitted: false},
        intents: intents,
        without_record: {:ok, []},
        unreadable_catalogue_records: []
      },
      attrs
    )
  end

  def intent(key, attrs \\ %{}) do
    own = %{strategy: nil, threats: [], expectations: [], tradeoffs: [], paths: []}

    intent =
      Map.merge(
        %{
          key: key,
          title: "Title of #{key}",
          known: true,
          capability: "Callers can recover.",
          strategy: "Return a result.",
          threats: ["A failure stops the program."],
          expectations: ["Callers will differ."],
          tradeoffs: ["Callers handle more cases."],
          own: own,
          decision: decision(:none),
          standing: :not_checked,
          group: :planned,
          sentence: "Adopted here. Nobody has checked it yet.",
          observation: nil
        },
        attrs
      )

    %{intent | own: Map.merge(own, intent.own)}
  end

  def without_record(key, attrs \\ %{}) do
    Map.merge(
      %{key: key, title: "Title of #{key}", category: "testing", why: :no_check},
      attrs
    )
  end

  def decision(choice, attrs \\ %{}) do
    Map.merge(%{choice: choice, by: nil, on: nil, sentence: nil}, attrs)
  end

  def observation(outcome, attrs \\ %{}) do
    observation =
      Map.merge(
        %{
          outcome: outcome,
          at: "2026-03-04T09:05:00+00:00",
          verifier: "checker",
          verifier_version: "1.2.0",
          revision: %{commit: "2222222bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb", uncommitted: false},
          note: nil,
          doubts: [],
          measures: [],
          findings_total: 0,
          findings: []
        },
        attrs
      )

    Map.put(observation, :trusted, observation.doubts == [])
  end

  def finding(attrs),
    do: Map.merge(%{kind: "location", value: nil, path: nil, line: nil, detail: nil}, attrs)

  def doubt(:older_check_code),
    do: %{reason: :older_check_code, sentence: "The check code has changed since."}

  def doubt(:intent_changed),
    do: %{reason: :intent_changed, sentence: "Nobody has checked the intent as it is now."}
end
