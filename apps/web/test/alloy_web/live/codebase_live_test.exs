defmodule AlloyWeb.CodebaseLiveTest do
  use AlloyWeb.ConnCase, async: true

  import Alloy.CodebasesFixtures
  import Alloy.ProjectsFixtures
  import Mox
  import Phoenix.LiveViewTest

  setup :verify_on_exit!

  # config/test.exs sets a codebase for this project and for no other.
  setup do
    %{project: project_fixture(%{key: "ledger", name: "Ledger"})}
  end

  defp open_page(conn, codebase) do
    stub(Alloy.GraphMock, :read_codebase, fn _catalogue, _repository -> {:ok, codebase} end)
    {:ok, view, _html} = live(conn, ~p"/projects/ledger/codebase")
    render_async(view)
    view
  end

  # The text a person reads, with a space between neighbouring elements.
  defp text(view, selector) do
    view
    |> render()
    |> String.replace("><", "> <")
    |> LazyHTML.from_fragment()
    |> LazyHTML.query(selector)
    |> LazyHTML.text()
    |> String.replace(~r/\s+/, " ")
    |> String.trim()
  end

  defp open(view, key), do: view |> element("#intent-#{key}-toggle") |> render_click()

  describe "what the code holds and what was decided" do
    setup %{conn: conn} do
      held =
        intent("held", %{
          standing: :held,
          group: :held,
          decision: decision(:adopted),
          observation: observation(:held)
        })

      not_held =
        intent("not-held", %{
          standing: :not_held,
          group: :needs_attention,
          observation: observation(:not_held, %{note: "12 crashes outside tests."})
        })

      drifted =
        intent("drifted", %{
          standing: :drifted,
          group: :needs_attention,
          decision: decision(:adopted),
          sentence: "Drifted. It was held here before.",
          observation: observation(:not_held)
        })

      unclear =
        intent("unclear", %{
          standing: :undetermined,
          group: :needs_attention,
          observation: observation(:undetermined, %{note: "The check stopped early."})
        })

      unchecked = intent("unchecked", %{decision: decision(:adopted)})

      declined =
        intent("declined", %{
          standing: :declined,
          group: :set_aside,
          decision: decision(:declined, %{sentence: "Decided by Ada Tester on 2 Mar 2026."}),
          own: %{expectations: ["This service never runs unattended."]}
        })

      intents = [not_held, drifted, unclear, held, unchecked, declined]
      %{view: open_page(conn, codebase(intents))}
    end

    test "puts each intent under how it stands", %{view: view} do
      assert has_element?(view, "#standing-held #intent-held")
      assert has_element?(view, "#standing-not-held #intent-not-held")
      assert has_element?(view, "#standing-not-held #intent-drifted")
      assert has_element?(view, "#standing-could-not-tell #intent-unclear")
      assert has_element?(view, "#standing-not-checked #intent-unchecked")
      assert has_element?(view, "#standing-set-aside #intent-declined")
      refute has_element?(view, "#standing-does-not-apply")
    end

    test "counts the standings and the decisions", %{view: view} do
      assert text(view, "#count-not_held") == "2 Not held"
      assert text(view, "#count-held") == "1 Held"
      assert text(view, "#decided-adopted") == "3 Adopted"
      assert text(view, "#decided-none") == "2 Not decided"
      assert text(view, "#decided-declined") == "1 Declined"
    end

    test "shows the decision beside each intent", %{view: view} do
      assert text(view, "#intent-not-held [data-decision]") == "Not decided"
      assert text(view, "#intent-held [data-decision]") == "Adopted"
      assert text(view, "#intent-declined [data-decision]") == "Declined"
    end

    test "says in the list what is wrong, what drifted and why one was declined", %{view: view} do
      assert text(view, "#intent-not-held") =~ "12 crashes outside tests."
      assert text(view, "#intent-drifted") =~ "It was held here before."
      assert text(view, "#intent-unclear") =~ "The check stopped early."
      assert text(view, "#intent-declined") =~ "This service never runs unattended."
    end

    test "gives the codebase's own reason when a declined intent is opened", %{view: view} do
      open(view, "declined")

      detail = text(view, "#intent-declined-detail")
      assert detail =~ "The reason This service never runs unattended."
      assert detail =~ "Decided by Ada Tester on 2 Mar 2026."
      refute detail =~ "What was found"
    end

    test "says that no check is in doubt", %{view: view} do
      assert text(view, "#checks-glance") =~ "4 checked, none in doubt"
      refute has_element?(view, "#shared-doubts")
      refute has_element?(view, "[data-doubt]")
    end
  end

  describe "one intent" do
    test "opens to why it matters and what was found, and closes again", %{conn: conn} do
      observation =
        observation(:not_held, %{
          note: "3 crashes.",
          measures: [%{name: "crashes", value: 3}, %{name: "logger declared", value: false}],
          findings_total: 30,
          findings: [
            finding(%{path: "lib/books.ex", line: 14, value: "exit", detail: "with a reason"}),
            finding(%{path: "lib/books.ex", line: 20}),
            finding(%{value: "no tests"})
          ]
        })

      view =
        open_page(
          conn,
          codebase([
            intent("errors", %{
              standing: :not_held,
              own: %{strategy: "Return a tuple.", paths: ["lib/books"]},
              observation: observation
            })
          ])
        )

      assert has_element?(view, "#intent-errors-toggle[aria-expanded=false]")
      refute render(view) =~ "Callers can recover."

      open(view, "errors")
      assert has_element?(view, "#intent-errors-toggle[aria-expanded=true]")

      detail = text(view, "#intent-errors-detail")
      assert detail =~ "What it gives Callers can recover."
      assert detail =~ "What it guards against A failure stops the program."
      assert detail =~ "What it expects Callers will differ."
      assert detail =~ "What it costs Callers handle more cases."
      assert detail =~ "What to do Return a result."
      assert detail =~ "What to do here Return a tuple."
      assert detail =~ "Only in lib/books"
      assert detail =~ "Checked by checker 1.2.0 on 4 Mar 2026 at 09:05 UTC."
      assert detail =~ "The code was at commit 2222222."
      assert detail =~ "Crashes 3"
      assert detail =~ "Logger declared No"
      assert detail =~ "The first 3 of 30 places in the code"
      assert detail =~ "lib/books.ex Line 14 exit, with a reason Line 20"
      assert detail =~ "No file named no tests"

      open(view, "errors")
      assert has_element?(view, "#intent-errors-toggle[aria-expanded=false]")
      refute render(view) =~ "Callers can recover."
    end

    test "that the catalogue does not have is said to be unknown", %{conn: conn} do
      view =
        open_page(
          conn,
          codebase([
            intent("team/gone", %{
              title: "team/gone",
              known: false,
              capability: nil,
              strategy: nil,
              threats: [],
              expectations: [],
              tradeoffs: [],
              observation: observation(:held),
              standing: :held_unrecorded
            })
          ])
        )

      assert text(view, "#intent-team--gone h3") == "An intent the catalogue does not have"
      assert text(view, "#intent-team--gone") =~ "Recorded as team/gone"

      open(view, "team--gone")
      detail = text(view, "#intent-team--gone-detail")
      assert detail =~ "what it asks is not known"
      refute detail =~ "Why it matters"
    end
  end

  describe "doubts about the checks" do
    test "that every check shares are explained once for the page", %{conn: conn} do
      shared = %{doubts: [doubt(:older_check_code)]}

      view =
        open_page(
          conn,
          codebase([
            intent("one", %{standing: :held, observation: observation(:held, shared)}),
            intent("two", %{standing: :not_held, observation: observation(:not_held, shared)}),
            intent("unchecked")
          ])
        )

      open(view, "one")
      open(view, "two")

      assert text(view, "#checks-glance") =~ "2 checked, all in doubt"
      assert text(view, "#shared-doubts") =~ "The check code has changed since."
      assert length(String.split(render(view), "The check code has changed since.")) == 2

      assert has_element?(view, "#intent-one [data-doubt]")
      assert has_element?(view, "#intent-two [data-doubt]")
      refute has_element?(view, "#intent-unchecked [data-doubt]")
      assert has_element?(view, "#intent-one-detail a[href='#shared-doubts']")
    end

    test "that only one check has are explained with its intent", %{conn: conn} do
      view =
        open_page(
          conn,
          codebase([
            intent("sound", %{standing: :held, observation: observation(:held)}),
            intent("changed", %{
              standing: :intent_changed,
              group: :needs_attention,
              sentence: "The intent has changed since this was checked.",
              observation: observation(:held, %{doubts: [doubt(:intent_changed)]})
            })
          ])
        )

      assert text(view, "#checks-glance") =~ "2 checked, 1 in doubt"
      refute has_element?(view, "#shared-doubts")
      refute has_element?(view, "#intent-sound [data-doubt]")

      # What was found of the earlier intent does not count as held now.
      assert text(view, "#count-held") == "1 Held"
      assert has_element?(view, "#standing-intent-changed #intent-changed [data-doubt]")
      assert text(view, "#intent-changed") =~ "The intent has changed since this was checked."

      open(view, "changed")
      assert text(view, "#intent-changed-detail") =~ "Nobody has checked the intent as it is now."
    end
  end

  describe "the intents with no check and no decision" do
    setup do
      %{checked: intent("held", %{standing: :held, observation: observation(:held)})}
    end

    defp with_without_record(intents, without_record),
      do: codebase(intents, %{without_record: without_record})

    test "are counted beside the others and listed by category on request", %{
      conn: conn,
      checked: checked
    } do
      without_record =
        {:ok,
         [
           without_record("craft/layers", %{title: "Keep layers apart", category: "design"}),
           without_record("craft/names", %{title: "Name things well", category: "design"}),
           without_record("craft/fuzz", %{title: "Fuzz the inputs", category: "testing"}),
           without_record("craft/loose", %{title: "Tie it down", category: nil})
         ]}

      view = open_page(conn, with_without_record([checked], without_record))

      assert text(view, "#count-held") == "1 Held"
      assert text(view, "#count-without-record") == "4 No check and no decision"
      assert has_element?(view, "#count-without-record a[href='#without-record']")
      assert text(view, "#without-record-title") == "No check and no decision 4"

      assert text(view, "#without-record-about") ==
               "These apply to this codebase. Nothing here checks them and no one has decided about them."

      assert has_element?(view, "#without-record-toggle[aria-expanded=false]")
      refute has_element?(view, "#without-record [data-intent]")

      view |> element("#without-record-toggle") |> render_click()

      assert has_element?(view, "#without-record-toggle[aria-expanded=true]")

      assert text(view, "#without-record-list") ==
               "Design Keep layers apart craft/layers Name things well craft/names " <>
                 "Testing Fuzz the inputs craft/fuzz No category Tie it down craft/loose"

      view |> element("#without-record-toggle") |> render_click()
      refute has_element?(view, "#without-record [data-intent]")
    end

    test "are told apart when some have a check with no result", %{conn: conn, checked: checked} do
      without_record =
        {:ok,
         [
           without_record("craft/fuzz"),
           without_record("craft/names"),
           without_record("craft/lint", %{why: :no_result})
         ]}

      view = open_page(conn, with_without_record([checked], without_record))

      assert text(view, "#count-without-record") == "3 No check and no decision"
      about = text(view, "#without-record-about")
      assert about =~ "Nothing here checks 2 of them."
      assert about =~ "For 1 of them there is a check, but no result is recorded here."

      view |> element("#without-record-toggle") |> render_click()

      assert has_element?(view, "#without-record-no-check [data-intent='craft/fuzz']")
      assert has_element?(view, "#without-record-no-result [data-intent='craft/lint']")
      refute has_element?(view, "#without-record-no-check [data-intent='craft/lint']")
    end

    test "are not said to lack a check when each has one", %{conn: conn} do
      without_record = {:ok, [without_record("craft/lint", %{why: :no_result})]}
      view = open_page(conn, with_without_record([], without_record))

      assert has_element?(view, "#codebase-empty")
      about = text(view, "#without-record-about")
      assert about =~ "There is a check for each, but no result is recorded here."
      refute about =~ "Nothing here checks"
    end

    test "are counted as none when every intent has a record", %{conn: conn, checked: checked} do
      view = open_page(conn, with_without_record([checked], {:ok, []}))

      assert text(view, "#count-without-record") == "0 No check and no decision"
      refute has_element?(view, "#without-record")
      refute has_element?(view, "#without-record-unknown")
    end

    test "are said to be unknown, with the reason, when they cannot be worked out", %{
      conn: conn,
      checked: checked
    } do
      reason = {:error, "the catalogue does not recognize what this codebase is written in"}
      view = open_page(conn, with_without_record([checked], reason))

      assert text(view, "#without-record-unknown") ==
               "Alloy could not work out which other intents apply to this codebase. " <>
                 "The catalogue does not recognize what this codebase is written in"

      refute has_element?(view, "#count-without-record")
      refute has_element?(view, "#without-record")
      assert has_element?(view, "#standing-held #intent-held")
    end
  end

  describe "reading the codebase" do
    test "shows that it is being read, and then what was read", %{conn: conn} do
      test = self()

      stub(Alloy.GraphMock, :read_codebase, fn _catalogue, _repository ->
        send(test, {:reading, self()})

        receive do
          :finish -> {:ok, codebase([intent("held", %{standing: :held})])}
        end
      end)

      {:ok, view, html} = live(conn, ~p"/projects/ledger/codebase")
      assert html =~ "Reading what is recorded in the codebase."
      refute has_element?(view, "#codebase")

      assert_receive {:reading, reader}
      send(reader, :finish)
      render_async(view)

      assert has_element?(view, "#intent-held")
      assert text(view, "#codebase-status") == "The codebase has been read."
    end

    test "reads it again when asked", %{conn: conn} do
      view = open_page(conn, codebase([]))
      assert has_element?(view, "#codebase-empty")

      stub(Alloy.GraphMock, :read_codebase, fn _catalogue, _repository ->
        {:ok, codebase([intent("new")])}
      end)

      view |> element("#read-again") |> render_click()
      render_async(view)

      assert has_element?(view, "#intent-new")
    end

    test "says why it could not be read, and recovers", %{conn: conn} do
      stub(Alloy.GraphMock, :read_codebase, fn _catalogue, _repository ->
        {:error, "The repository has no records."}
      end)

      {:ok, view, _html} = live(conn, ~p"/projects/ledger/codebase")
      render_async(view)

      assert text(view, "#codebase-failure") =~ "This codebase could not be read"
      assert text(view, "#codebase-failure") =~ "The repository has no records."

      stub(Alloy.GraphMock, :read_codebase, fn _catalogue, _repository -> {:ok, codebase([])} end)
      view |> element("#read-again") |> render_click()
      render_async(view)

      refute has_element?(view, "#codebase-failure")
      assert has_element?(view, "#codebase")
    end

    @tag :capture_log
    test "says so in plain words when reading it crashes", %{conn: conn} do
      stub(Alloy.GraphMock, :read_codebase, fn _catalogue, _repository -> exit(:boom) end)

      {:ok, view, _html} = live(conn, ~p"/projects/ledger/codebase")
      render_async(view)

      assert text(view, "#codebase-failure") =~ "Something went wrong while it was being read."
      refute render(view) =~ "boom"
    end

    test "names the catalogue records that could not be read", %{conn: conn} do
      view =
        open_page(conn, codebase([], %{unreadable_catalogue_records: ["intents/broken.toml"]}))

      assert text(view, "#unreadable-records") =~ "intents/broken.toml"
    end

    test "says when the code has changes that are not committed", %{conn: conn} do
      revision = %{commit: "3333333ccccccccccccccccccccccccccccccccc", uncommitted: true}
      view = open_page(conn, codebase([], %{revision: revision}))

      assert render(view) |> LazyHTML.from_fragment() |> LazyHTML.text() =~
               "3333333, with changes not yet committed"
    end
  end

  describe "finding the page" do
    test "the project page links to it", %{conn: conn, project: project} do
      stub(Alloy.GraphMock, :read_codebase, fn _catalogue, _repository -> {:ok, codebase([])} end)
      {:ok, view, _html} = live(conn, ~p"/projects/#{project}")

      assert {:ok, page, _html} =
               view
               |> element("#codebase-link")
               |> render_click()
               |> follow_redirect(conn, ~p"/projects/ledger/codebase")

      assert render_async(page) =~ "Ledger codebase"
    end

    test "a project with no codebase to read has no link and no page", %{conn: conn} do
      other = project_fixture(%{key: "other", name: "Other"})
      {:ok, view, _html} = live(conn, ~p"/projects/#{other}")

      refute has_element?(view, "#codebase-link")
      assert_error_sent 404, fn -> get(conn, ~p"/projects/other/codebase") end
    end

    test "an unknown project is not found", %{conn: conn} do
      assert_error_sent 404, fn -> get(conn, ~p"/projects/nowhere/codebase") end
    end
  end
end
