defmodule Alloy.CodebasesTest do
  use ExUnit.Case, async: true

  import Alloy.CodebasesFixtures
  import Mox

  alias Alloy.Codebases
  alias Alloy.Projects.Project

  setup :verify_on_exit!

  test "reads the folder that is configured for the project" do
    expect(Alloy.GraphMock, :read_codebase, fn "/test/catalogue", "/test/codebases/ledger" ->
      {:ok, codebase([])}
    end)

    assert Codebases.configured?(%Project{key: "ledger"})
    assert {:ok, %{name: "Ledger"}} = Codebases.read(%Project{key: "ledger"})
  end

  test "reads nothing for a project with no folder" do
    refute Codebases.configured?(%Project{key: "other"})

    assert Codebases.read(%Project{key: "other"}) ==
             {:error, "Alloy is not set up to read this project's code."}
  end
end
