defmodule AlloyWeb.CodebaseLive.Components do
  @moduledoc """
  The parts of the codebase page: the counts at the top, the notice about
  doubts that every check shares, one intent with its reasons and what was
  found, and the intents that nothing is recorded about.
  """
  use AlloyWeb, :html

  alias AlloyWeb.CodebaseLive.Overview

  @sections %{
    not_held: %{
      title: "Not held",
      icon: "hero-x-circle",
      tone: "text-tone-error",
      about: "The latest check found that the code does not do this."
    },
    intent_changed: %{
      title: "Changed since the check",
      icon: "hero-arrow-path-rounded-square",
      tone: "text-tone-warning",
      about: "The intent asks something else now, and the code has not been checked against it."
    },
    could_not_tell: %{
      title: "Could not tell",
      icon: "hero-question-mark-circle",
      tone: "text-tone-warning",
      about: "The latest check could not decide."
    },
    held: %{
      title: "Held",
      icon: "hero-check-circle",
      tone: "text-tone-success",
      about: "The latest check found that the code does this."
    },
    not_checked: %{
      title: "Not checked",
      icon: "hero-minus-circle",
      tone: "text-base-content/70",
      about: "Nobody has looked at the code for this yet."
    },
    does_not_apply: %{
      title: "Does not apply",
      icon: "hero-no-symbol",
      tone: "text-base-content/70",
      about: "The latest check found that this has no bearing on the codebase."
    },
    set_aside: %{
      title: "Declined or put off",
      icon: "hero-archive-box",
      tone: "text-base-content/70",
      about: "This codebase decided against it, or left it for later."
    }
  }

  # Counted on every visit, so that a zero is said and not left to be guessed.
  @always_counted [:not_held, :held]

  @decisions [adopted: "Adopted", none: "Not decided", deferred: "Put off", declined: "Declined"]

  attr :overview, :map, required: true

  attr :without_record, :any,
    required: true,
    doc: "what `Overview.without_record/1` gave in an ok tuple, or why it is not known"

  def glance(assigns) do
    assigns = assign(assigns, :standings, standing_counts(assigns.overview.sections))

    ~H"""
    <section
      id="codebase-glance"
      aria-label="At a glance"
      class="grid gap-x-10 gap-y-8 rounded-box border border-base-300 p-5 sm:p-6 lg:grid-cols-[1fr_auto_auto]"
    >
      <div>
        <h2 class="text-sm font-semibold">How the code stands</h2>
        <ul class="mt-3 flex flex-wrap gap-x-8 gap-y-4">
          <.count
            :for={{id, count} <- @standings}
            id={"count-#{id}"}
            count={count}
            section_id={section_id(id)}
            section={section(id)}
          />
          <.count
            :if={match?({:ok, _found}, @without_record)}
            id="count-without-record"
            count={elem(@without_record, 1).total}
            section_id="without-record"
            section={without_record_heading()}
          />
        </ul>
      </div>

      <div>
        <h2 class="text-sm font-semibold">What was decided</h2>
        <ul class="mt-3 space-y-1.5 text-sm">
          <li
            :for={{choice, label} <- decision_labels()}
            :if={count = @overview.decisions[choice]}
            id={"decided-#{choice}"}
          >
            <span class="inline-block min-w-6 font-semibold tabular-nums">{count}</span>
            {label}
          </li>
        </ul>
      </div>

      <div id="checks-glance">
        <h2 class="text-sm font-semibold">Whether the checks still count</h2>
        <div class="mt-3 space-y-1.5 text-sm">
          <p class="flex items-center gap-1.5">
            <.icon
              :if={@overview.checks.in_doubt > 0}
              name="hero-exclamation-triangle"
              class="size-4 shrink-0 text-tone-warning"
            />
            {checks_words(@overview.checks)}
          </p>
          <p :if={@overview.checks.latest} class="text-base-content/70">
            Latest check {day(@overview.checks.latest)}
          </p>
        </div>
      </div>
    </section>
    """
  end

  attr :id, :string, required: true
  attr :count, :integer, required: true
  attr :section_id, :string, required: true
  attr :section, :map, required: true

  defp count(assigns) do
    ~H"""
    <li id={@id}>
      <a
        href={@count > 0 && "##{@section_id}"}
        class={["block rounded-field", @count > 0 && "group", focus_ring()]}
      >
        <span class="block text-3xl font-semibold tabular-nums">{@count}</span>
        <span class="mt-1 flex items-center gap-1.5 text-sm group-hover:underline">
          <.icon name={@section.icon} class={"size-4 #{@section.tone}"} />
          {@section.title}
        </span>
      </a>
    </li>
    """
  end

  attr :without_record, :any, required: true

  def without_record_unknown(%{without_record: {:error, reason}} = assigns) do
    assigns = assign(assigns, :reason, capitalized(reason))

    ~H"""
    <p id="without-record-unknown" class="max-w-prose text-sm text-base-content/70 wrap-anywhere">
      Alloy could not work out which other intents apply to this codebase. {@reason}
    </p>
    """
  end

  def without_record_unknown(assigns), do: ~H""

  attr :overview, :map, required: true

  def shared_doubts(assigns) do
    ~H"""
    <section
      :if={@overview.shared_doubts != []}
      id="shared-doubts"
      aria-labelledby="shared-doubts-title"
      class="flex scroll-mt-6 gap-3 rounded-box bg-warning/10 p-5"
    >
      <.icon name="hero-exclamation-triangle" class="mt-0.5 size-5 shrink-0 text-tone-warning" />
      <div class="max-w-prose space-y-2 text-sm">
        <h2 id="shared-doubts-title" class="text-base font-semibold">
          All {@overview.checks.total} checks are in doubt
        </h2>
        <p>
          What you see below is what was found at the time. {same_reasons(@overview.shared_doubts)}
        </p>
        <ul class="list-disc space-y-1 pl-5">
          <li :for={doubt <- @overview.shared_doubts}>{doubt.sentence}</li>
        </ul>
      </div>
    </section>
    """
  end

  attr :id, :atom, required: true
  attr :intents, :list, required: true
  attr :open, :any, required: true, doc: "the keys of the intents that are open"
  attr :shared_doubts, :list, required: true
  attr :revision, :map, required: true, doc: "where the code stands now, or nil"

  def standing_section(assigns) do
    ~H"""
    <section id={section_id(@id)} aria-labelledby={"#{section_id(@id)}-title"} class="scroll-mt-6">
      <h2 id={"#{section_id(@id)}-title"} class="flex items-center gap-2 text-lg font-semibold">
        <.icon name={section(@id).icon} class={"size-5 #{section(@id).tone}"} />
        {section(@id).title}
        <span class="font-normal text-base-content/70 tabular-nums">{length(@intents)}</span>
      </h2>
      <p class="mt-1 text-sm text-base-content/70">{section(@id).about}</p>
      <ul class="mt-4 divide-y divide-base-300 rounded-box border border-base-300">
        <.intent
          :for={intent <- @intents}
          intent={intent}
          open={MapSet.member?(@open, intent.key)}
          shared_doubts={@shared_doubts}
          revision={@revision}
        />
      </ul>
    </section>
    """
  end

  attr :without_record, :any, required: true
  attr :open, :boolean, required: true

  def without_record_section(%{without_record: {:ok, %{total: total} = found}} = assigns)
      when total > 0 do
    assigns = assign(assigns, found: found, heading: without_record_heading())

    ~H"""
    <section id="without-record" aria-labelledby="without-record-title" class="scroll-mt-6">
      <h2 id="without-record-title" class="flex items-center gap-2 text-lg font-semibold">
        <.icon name={@heading.icon} class={"size-5 #{@heading.tone}"} />
        {@heading.title}
        <span class="font-normal text-base-content/70 tabular-nums">{@found.total}</span>
      </h2>
      <p id="without-record-about" class="mt-1 max-w-prose text-pretty text-sm text-base-content/70">
        {without_record_about(@found)}
      </p>
      <div class="mt-4 rounded-box border border-base-300">
        <button
          type="button"
          id="without-record-toggle"
          phx-click="toggle_without_record"
          aria-expanded={to_string(@open)}
          aria-controls="without-record-list"
          class={[
            "flex w-full cursor-pointer items-start gap-2 rounded-field p-4 text-left font-medium hover:underline",
            focus_ring()
          ]}
        >
          <.chevron open={@open} /> List by category
        </button>
        <div id="without-record-list" hidden={!@open}>
          <div
            :if={@open}
            class="space-y-8 border-t border-base-300 bg-base-200 px-4 py-6 sm:pl-10"
          >
            <div :for={{why, categories} <- @found.groups} id={without_record_group_id(why)}>
              <h3 :if={@found.no_result > 0} class="mb-4 font-semibold">
                {without_record_group_title(why)}
              </h3>
              <div class="gap-x-10 lg:columns-2">
                <div :for={{category, intents} <- categories} class="mb-6 break-inside-avoid">
                  <h4 class="text-sm font-semibold">{category_title(category)}</h4>
                  <ul class="mt-2 space-y-2 text-sm">
                    <li :for={intent <- intents} data-intent={intent.key}>
                      {intent.title}
                      <span class="block font-mono text-xs text-base-content/70 wrap-anywhere">
                        {intent.key}
                      </span>
                    </li>
                  </ul>
                </div>
              </div>
            </div>
          </div>
        </div>
      </div>
    </section>
    """
  end

  def without_record_section(assigns), do: ~H""

  attr :open, :boolean, required: true

  defp chevron(assigns) do
    ~H"""
    <.icon
      name="hero-chevron-right"
      class={"mt-1 size-4 shrink-0 motion-safe:transition-transform #{@open && "rotate-90"}"}
    />
    """
  end

  attr :intent, :map, required: true
  attr :open, :boolean, required: true
  attr :shared_doubts, :list, required: true
  attr :revision, :map, required: true

  defp intent(assigns) do
    assigns = assign(assigns, :dom_id, intent_id(assigns.intent.key))

    ~H"""
    <li id={@dom_id}>
      <div class="flex flex-col gap-x-6 gap-y-2 p-4 sm:flex-row sm:items-start sm:justify-between">
        <div class="min-w-0 flex-1">
          <h3>
            <button
              type="button"
              id={"#{@dom_id}-toggle"}
              phx-click="toggle"
              phx-value-key={@intent.key}
              aria-expanded={to_string(@open)}
              aria-controls={"#{@dom_id}-detail"}
              class={[
                "flex w-full cursor-pointer items-start gap-2 rounded-field text-left font-medium hover:underline",
                focus_ring()
              ]}
            >
              <.chevron open={@open} />
              <span>{title(@intent)}</span>
            </button>
          </h3>
          <div class="mt-1 space-y-1 pl-6 text-sm text-base-content/80">
            <p :for={line <- brief(@intent)} class="max-w-prose wrap-anywhere">{line}</p>
            <.record_key :if={!@intent.known} key={@intent.key} />
          </div>
        </div>
        <div class="flex shrink-0 flex-wrap items-center gap-x-4 gap-y-1 pl-6 text-sm sm:pt-0.5">
          <.doubt_mark observation={@intent.observation} shared_doubts={@shared_doubts} />
          <.decision_mark choice={@intent.decision.choice} />
        </div>
      </div>
      <div id={"#{@dom_id}-detail"} hidden={!@open}>
        <.detail
          :if={@open}
          intent={@intent}
          shared_doubts={@shared_doubts}
          revision={@revision}
        />
      </div>
    </li>
    """
  end

  attr :observation, :map, required: true
  attr :shared_doubts, :list, required: true

  # Quiet when the page has already said why, and louder when this check has a
  # reason of its own.
  defp doubt_mark(%{observation: %{trusted: false}} = assigns) do
    assigns =
      assign(assigns, :own, Overview.own_doubts(assigns.observation, assigns.shared_doubts) != [])

    ~H"""
    <span data-doubt class={["flex items-center gap-1", !@own && "text-base-content/70"]}>
      <.icon
        name="hero-exclamation-triangle"
        class={"size-4 #{@own && "text-tone-warning"}"}
      /> Check in doubt
    </span>
    """
  end

  defp doubt_mark(assigns), do: ~H""

  attr :choice, :atom, required: true

  defp decision_mark(assigns) do
    ~H"""
    <span
      data-decision={@choice}
      class={[
        "rounded-field border px-2 py-0.5",
        if(@choice == :none,
          do: "border-dashed border-base-content/60 font-medium",
          else: "border-transparent bg-base-300"
        )
      ]}
    >
      {decision_labels()[@choice]}
    </span>
    """
  end

  attr :intent, :map, required: true
  attr :shared_doubts, :list, required: true
  attr :revision, :map, required: true

  defp detail(assigns) do
    ~H"""
    <div class="grid gap-x-10 gap-y-8 border-t border-base-300 bg-base-200 px-4 py-6 sm:pl-10 lg:grid-cols-2">
      <div class="min-w-0 space-y-6">
        <section :if={@intent.known} class="space-y-4">
          <h4 class="font-semibold">Why it matters</h4>
          <.term title="What it gives" texts={List.wrap(@intent.capability)} />
          <.term title="What it guards against" texts={@intent.threats} />
          <.term title="What it expects" texts={@intent.expectations} />
          <.term title="What it costs" texts={@intent.tradeoffs} />
          <.term title="What to do" texts={List.wrap(@intent.strategy)} />
        </section>
        <p :if={!@intent.known} class="max-w-prose text-sm">
          The catalogue does not have this intent, so what it asks is not known.
        </p>

        <section :if={own_terms?(@intent.own)} class="space-y-4">
          <h4 class="font-semibold">What this codebase adds</h4>
          <.term title="What to do here" texts={List.wrap(@intent.own.strategy)} />
          <.term title="What it guards against here" texts={@intent.own.threats} />
          <.term title={own_expectations_title(@intent)} texts={@intent.own.expectations} />
          <.term title="What it costs here" texts={@intent.own.tradeoffs} />
          <.term title="Only in" texts={@intent.own.paths} mono />
        </section>
        <.record_key :if={@intent.known} key={@intent.key} />
      </div>

      <div class="min-w-0 space-y-6">
        <section class="space-y-2 text-sm">
          <h4 class="text-base font-semibold">How it stands</h4>
          <p class="max-w-prose">{@intent.sentence}</p>
          <p :if={@intent.decision.sentence} class="max-w-prose">{@intent.decision.sentence}</p>
        </section>
        <.found
          :if={@intent.observation}
          observation={@intent.observation}
          shared_doubts={@shared_doubts}
          revision={@revision}
        />
      </div>
    </div>
    """
  end

  attr :title, :string, required: true
  attr :texts, :list, required: true
  attr :mono, :boolean, default: false

  defp term(assigns) do
    ~H"""
    <div :if={@texts != []} class="max-w-prose text-sm">
      <h5 class="text-base-content/70">{@title}</h5>
      <p :for={text <- @texts} class={["mt-0.5 wrap-anywhere", @mono && "font-mono text-xs"]}>
        {text}
      </p>
    </div>
    """
  end

  attr :key, :string, required: true

  defp record_key(assigns) do
    ~H"""
    <p class="text-xs text-base-content/70">
      Recorded as <span class="font-mono wrap-anywhere">{@key}</span>
    </p>
    """
  end

  attr :observation, :map, required: true
  attr :shared_doubts, :list, required: true
  attr :revision, :map, required: true

  defp found(assigns) do
    assigns =
      assign(
        assigns,
        :own_doubts,
        Overview.own_doubts(assigns.observation, assigns.shared_doubts)
      )

    ~H"""
    <section class="space-y-4 text-sm">
      <h4 class="text-base font-semibold">What was found</h4>
      <div class="max-w-prose space-y-2">
        <p :if={@observation.note} class="wrap-anywhere">{@observation.note}</p>
        <p class="text-base-content/70">
          {checked_words(@observation)}
          <span :if={@observation.revision}>
            The code was at <.commit revision={@observation.revision} />.
          </span>
        </p>
      </div>

      <div :if={!@observation.trusted} class="flex max-w-prose gap-2">
        <.icon name="hero-exclamation-triangle" class="mt-0.5 size-4 shrink-0 text-tone-warning" />
        <div class="space-y-1">
          <p :for={doubt <- @own_doubts}>{doubt.sentence}</p>
          <p :if={@shared_doubts != []}>
            This check is in doubt for the <a
              href="#shared-doubts"
              class={["rounded-field underline", focus_ring()]}
            >
              reasons every check here shares</a>.
          </p>
        </div>
      </div>

      <div :if={@observation.measures != []}>
        <h5 class="text-base-content/70">Counts</h5>
        <dl class="mt-1 max-w-md divide-y divide-base-300">
          <div
            :for={measure <- @observation.measures}
            class="flex items-baseline justify-between gap-4 py-1"
          >
            <dt>{capitalized(measure.name)}</dt>
            <dd class="font-medium tabular-nums">{measured(measure.value)}</dd>
          </div>
        </dl>
      </div>

      <.places :if={@observation.findings != []} observation={@observation} />
    </section>
    """
  end

  attr :observation, :map, required: true

  defp places(assigns) do
    assigns =
      assign(
        assigns,
        :by_file,
        Enum.chunk_by(assigns.observation.findings, & &1.path)
      )

    ~H"""
    <div>
      <h5 class="text-base-content/70">{places_title(@observation)}</h5>
      <ul class="mt-2 space-y-3">
        <li :for={[first | _] = findings <- @by_file}>
          <p class="font-mono text-xs font-medium wrap-anywhere">{first.path || "No file named"}</p>
          <ul class="mt-1 space-y-1">
            <li :for={finding <- findings} class="flex gap-3 text-xs">
              <span :if={finding.line} class="w-14 shrink-0 text-base-content/70 tabular-nums">
                Line {finding.line}
              </span>
              <span
                :if={text = finding_text(finding)}
                class="line-clamp-2 min-w-0 font-mono wrap-anywhere"
              >
                {text}
              </span>
            </li>
          </ul>
        </li>
      </ul>
    </div>
    """
  end

  attr :revision, :map, required: true

  def commit(assigns) do
    ~H"""
    commit
    <span class="font-mono text-xs">{String.slice(@revision.commit, 0, 7)}</span><span :if={
      @revision.uncommitted
    }>, with changes not yet committed</span>
    """
  end

  defp section(id), do: Map.fetch!(@sections, id)

  defp section_id(id), do: "standing-#{id |> to_string() |> String.replace("_", "-")}"

  defp intent_id(key), do: "intent-#{String.replace(key, "/", "--")}"

  defp standing_counts(sections) do
    counts = Map.new(sections, fn {id, intents} -> {id, length(intents)} end)

    for id <- Overview.section_ids(),
        count = Map.get(counts, id, 0),
        count > 0 or id in @always_counted,
        do: {id, count}
  end

  defp without_record_heading do
    %{
      title: "No check and no decision",
      icon: "hero-eye-slash",
      tone: "text-base-content/70"
    }
  end

  defp without_record_about(%{no_result: 0}) do
    "These apply to this codebase. Nothing here checks them and no one has decided about them."
  end

  defp without_record_about(%{no_check: 0}) do
    "These apply to this codebase and no one has decided about them. " <>
      "There is a check for each, but no result is recorded here."
  end

  defp without_record_about(%{no_check: no_check, no_result: no_result}) do
    "These apply to this codebase and no one has decided about them. " <>
      "Nothing here checks #{no_check} of them. " <>
      "For #{no_result} of them there is a check, but no result is recorded here."
  end

  defp without_record_group_id(:no_check), do: "without-record-no-check"
  defp without_record_group_id(:no_result), do: "without-record-no-result"

  defp without_record_group_title(:no_check), do: "Nothing here checks these"

  defp without_record_group_title(:no_result),
    do: "There is a check, but no result is recorded here"

  defp category_title(nil), do: "No category"
  defp category_title(category), do: capitalized(category)

  defp decision_labels, do: @decisions

  defp checks_words(%{total: 0}), do: "Nothing has been checked"
  defp checks_words(%{total: total, in_doubt: 0}), do: "#{total} checked, none in doubt"
  defp checks_words(%{total: total, in_doubt: total}), do: "#{total} checked, all in doubt"
  defp checks_words(%{total: total, in_doubt: n}), do: "#{total} checked, #{n} in doubt"

  defp same_reasons([_one]), do: "The same reason to doubt it applies to every check:"
  defp same_reasons(_several), do: "The same reasons to doubt it apply to every check:"

  defp title(%{known: true, title: title}), do: title
  defp title(%{known: false}), do: "An intent the catalogue does not have"

  # What a reader of the list needs before opening an intent: why it was set
  # aside, what changed, or what the check found wrong.
  defp brief(%{group: :set_aside} = intent), do: intent.own.expectations

  defp brief(%{standing: standing} = intent) when standing in [:intent_changed, :drifted],
    do: [intent.sentence | note(intent)]

  defp brief(%{standing: standing} = intent) when standing in [:not_held, :undetermined],
    do: note(intent)

  defp brief(_intent), do: []

  defp note(%{observation: %{note: note}}) when is_binary(note), do: [note]
  defp note(_intent), do: []

  defp own_terms?(own) do
    own.strategy != nil or
      Enum.any?([own.threats, own.expectations, own.tradeoffs, own.paths], &(&1 != []))
  end

  defp own_expectations_title(%{group: :set_aside}), do: "The reason"
  defp own_expectations_title(_intent), do: "What it expects here"

  defp checked_words(observation) do
    who = [observation.verifier, observation.verifier_version] |> Enum.reject(&is_nil/1)
    by = if who != [], do: " by #{Enum.join(who, " ")}"
    on = if observation.at, do: " on #{moment(observation.at)}"

    "Checked#{by}#{on}."
  end

  defp places_title(%{findings_total: total, findings: findings}) do
    case {length(findings), total} do
      {1, 1} -> "The place in the code"
      {total, total} -> "All #{total} places in the code"
      {listed, total} -> "The first #{listed} of #{total} places in the code"
    end
  end

  defp finding_text(%{value: nil, detail: nil}), do: nil

  defp finding_text(%{value: value, detail: detail}),
    do: [value, detail] |> Enum.reject(&is_nil/1) |> Enum.join(", ")

  defp measured(true), do: "Yes"
  defp measured(false), do: "No"
  defp measured(value), do: value

  defp capitalized(<<first::utf8, rest::binary>>), do: String.upcase(<<first::utf8>>) <> rest

  defp day(at), do: at |> time() |> Calendar.strftime("%-d %b %Y")
  defp moment(at), do: at |> time() |> Calendar.strftime("%-d %b %Y at %H:%M UTC")

  defp time(at) do
    {:ok, time, 0} = DateTime.from_iso8601(at)
    time
  end

  defp focus_ring do
    "focus-visible:outline-2 focus-visible:outline-offset-4 focus-visible:outline-base-content"
  end
end
