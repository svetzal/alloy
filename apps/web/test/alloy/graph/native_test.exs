defmodule Alloy.Graph.NativeTest do
  use ExUnit.Case, async: true

  alias Alloy.Graph.Native

  @fixtures Path.expand("../../../../../crates/alloy-graph/tests/fixtures", __DIR__)
  @catalogue Path.join(@fixtures, "atlas")
  @repository Path.join(@fixtures, "repo")

  test "reads how each intent stands in a codebase, or says why it cannot" do
    assert {:ok, codebase} = Native.read_codebase(@catalogue, @repository)

    assert %{name: "Sample service", description: "A small service" <> _} = codebase

    # Known only when git can be run from inside the Erlang VM.
    assert %{commit: <<_::binary-size(40)>>, uncommitted: _} = codebase.revision
    assert codebase.unreadable_catalogue_records == ["intents/craftsperson/broken.toml"]

    assert Enum.map(codebase.intents, &{&1.key, &1.standing, &1.group}) == [
             {"craftsperson/document-public-items", :intent_changed, :needs_attention},
             {"craftsperson/isolate-functional-core", :held_unrecorded, :needs_attention},
             {"craftsperson/rust/isolate-functional-core", :drifted, :needs_attention},
             {"craftsperson/odd-relation", :not_checked, :planned},
             {"craftsperson/rust/sparse", :declined, :set_aside}
           ]

    intents = Map.new(codebase.intents, &{&1.key, &1})

    assert %{
             title: "Isolate the functional core in Rust",
             known: true,
             threats: ["Async and I/O types leak into domain functions."],
             own: %{paths: ["crates/pricing"]},
             decision: %{choice: :adopted, by: "Stacey Vetzal", on: "2026-11-18"},
             sentence: "Drifted. " <> _,
             observation: %{
               outcome: :not_held,
               at: "2026-12-02T16:30:00+00:00",
               verifier: "cmv",
               verifier_version: nil,
               revision: %{commit: "2222222" <> _, uncommitted: false},
               trusted: false,
               measures: [%{name: "core crates", value: 2} | _],
               findings_total: 2,
               findings: [%{path: "crates/pricing/Cargo.toml", line: 14} | _]
             }
           } = intents["craftsperson/rust/isolate-functional-core"]

    assert %{decision: %{choice: :none, on: nil}, observation: %{revision: %{uncommitted: true}}} =
             intents["craftsperson/isolate-functional-core"]

    assert %{observation: nil} = intents["craftsperson/rust/sparse"]

    # Nothing in this repository says what it is written in.
    assert {:error, "the catalogue does not recognize" <> _} = codebase.without_record

    missing = Path.join(@fixtures, "nowhere")

    assert Native.read_codebase(@catalogue, missing) ==
             {:error, "The repository folder #{missing} does not exist."}
  end
end
