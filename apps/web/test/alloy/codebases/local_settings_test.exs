defmodule Alloy.Codebases.LocalSettingsTest do
  use ExUnit.Case, async: true

  alias Alloy.Codebases.LocalSettings

  doctest LocalSettings

  defp folders(codebases), do: LocalSettings.parse!("/catalogue", codebases)[:folders]

  test "sets nothing when the variables are missing or blank" do
    assert LocalSettings.parse!(nil, nil) == [catalogue_dir: nil, folders: %{}]
    assert LocalSettings.parse!(" ", " ") == [catalogue_dir: nil, folders: %{}]
  end

  test "reads several codebases, and ignores spaces and blank entries" do
    assert folders(" ledger = /code/ledger ,, context-mixer=/code/mixer, ") == %{
             "ledger" => "/code/ledger",
             "context-mixer" => "/code/mixer"
           }
  end

  test "keeps spaces and equals signs inside a path" do
    assert folders("ledger=/my code/a=b") == %{"ledger" => "/my code/a=b"}
  end

  test "refuses an entry that is not a project key and a path" do
    for entry <- ["ledger", "=/code/ledger", "Not A Key=/code/ledger"] do
      assert_raise ArgumentError, ~r/Write each entry as project-key=\/absolute\/path/, fn ->
        folders(entry)
      end
    end
  end

  test "refuses a path that is not absolute, and names the variable" do
    for path <- ["code/ledger", "~/code/ledger", ""] do
      assert_raise ArgumentError, ~r/ALLOY_LOCAL_CODEBASES.*Give an absolute path/, fn ->
        folders("ledger=#{path}")
      end
    end

    assert_raise ArgumentError, ~r/ALLOY_CATALOGUE_DIR.*Give an absolute path/, fn ->
      LocalSettings.parse!("catalogue", nil)
    end
  end

  test "refuses a project that is named twice" do
    assert_raise ArgumentError, ~r/names the project "ledger" twice/, fn ->
      folders("ledger=/a,ledger=/b")
    end
  end
end
