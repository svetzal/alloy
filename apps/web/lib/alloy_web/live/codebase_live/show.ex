defmodule AlloyWeb.CodebaseLive.Show do
  @moduledoc """
  How one project's code stands against the engineering intents, and which of
  those that apply to it have neither a decision nor a check. The page changes
  nothing.

  It exists only for a project whose code this machine is set up to read. See
  `Alloy.Codebases`.
  """
  use AlloyWeb, :live_view

  import AlloyWeb.CodebaseLive.Components

  alias Alloy.Codebases
  alias Alloy.Projects
  alias AlloyWeb.CodebaseLive.Overview

  @impl true
  def render(assigns) do
    ~H"""
    <Layouts.app flash={@flash} projects={@projects} current_project={@project} wide>
      <div class="flex flex-col gap-4 pb-4 sm:flex-row sm:items-start sm:justify-between">
        <div class="max-w-prose">
          <h1 class="text-2xl font-semibold">{@project.name} codebase</h1>
          <p class="mt-1 text-sm text-base-content/80">
            How the code stands against the engineering intents.
          </p>
          <p
            :if={@codebase.ok? && @codebase.result.revision}
            class="mt-1 text-sm text-base-content/70"
          >
            The code is now at <.commit revision={@codebase.result.revision} />
          </p>
        </div>
        <div class="flex shrink-0 gap-2">
          <.button class="btn" navigate={~p"/projects/#{@project}"}>Back</.button>
          <.button
            id="read-again"
            class="btn"
            phx-click="read_again"
            aria-disabled={to_string(reading?(@codebase))}
          >
            <.icon name="hero-arrow-path" /> Read again
          </.button>
        </div>
      </div>

      <p id="codebase-status" role="status" class={!reading?(@codebase) && "sr-only"}>
        {status(@codebase)}
      </p>

      <%= cond do %>
        <% @codebase.failed -> %>
          <section
            id="codebase-failure"
            role="alert"
            class="max-w-prose rounded-box border border-base-300 p-5"
          >
            <h2 class="flex items-center gap-2 font-semibold">
              <.icon name="hero-exclamation-circle" class="size-5 text-tone-error" />
              This codebase could not be read
            </h2>
            <p class="mt-2 text-sm wrap-anywhere">{failure(@codebase.failed)}</p>
          </section>
        <% @codebase.ok? -> %>
          <.codebase
            codebase={@codebase.result}
            open={@open}
            without_record_open={@without_record_open}
          />
        <% true -> %>
      <% end %>
    </Layouts.app>
    """
  end

  attr :codebase, :map, required: true
  attr :open, :any, required: true
  attr :without_record_open, :boolean, required: true

  defp codebase(assigns) do
    assigns =
      assigns
      |> assign(:overview, Overview.build(assigns.codebase.intents))
      |> assign(:without_record, without_record(assigns.codebase))

    ~H"""
    <div id="codebase" class="space-y-10">
      <div class="space-y-4">
        <p :if={@overview.total == 0} id="codebase-empty">
          This codebase has no decision and no check recorded about any intent yet.
        </p>
        <.glance :if={@overview.total > 0} overview={@overview} without_record={@without_record} />
        <.without_record_unknown without_record={@without_record} />
        <.shared_doubts overview={@overview} />
      </div>

      <.standing_section
        :for={{id, intents} <- @overview.sections}
        id={id}
        intents={intents}
        open={@open}
        shared_doubts={@overview.shared_doubts}
        revision={@codebase.revision}
      />

      <.without_record_section without_record={@without_record} open={@without_record_open} />

      <section
        :if={@codebase.unreadable_catalogue_records != []}
        id="unreadable-records"
        class="max-w-prose text-sm"
      >
        <h2 class="font-semibold">Catalogue records that could not be read</h2>
        <p class="mt-1">Nothing is known of the intents in these files.</p>
        <ul class="mt-2 space-y-1 font-mono text-xs">
          <li :for={record <- @codebase.unreadable_catalogue_records} class="wrap-anywhere">
            {record}
          </li>
        </ul>
      </section>
    </div>
    """
  end

  @impl true
  def mount(%{"project_key" => project_key}, _session, socket) do
    project = Projects.get_project_by_key!(project_key)

    if not Codebases.configured?(project) do
      raise AlloyWeb.NotFoundError
    end

    {:ok,
     socket
     |> assign(:page_title, "#{project.name} codebase")
     |> assign(:project, project)
     |> assign(:projects, Projects.list_projects())
     |> assign(:open, MapSet.new())
     |> assign(:without_record_open, false)
     |> read_codebase()}
  end

  @impl true
  def handle_event("read_again", _params, socket) do
    if reading?(socket.assigns.codebase) do
      {:noreply, socket}
    else
      {:noreply, read_codebase(socket)}
    end
  end

  def handle_event("toggle", %{"key" => key}, socket) do
    {:noreply, update(socket, :open, &toggle(&1, key))}
  end

  def handle_event("toggle_without_record", _params, socket) do
    {:noreply, update(socket, :without_record_open, &(not &1))}
  end

  # What was read before stays on the page until the new reading arrives.
  defp read_codebase(socket) do
    project = socket.assigns.project

    assign_async(socket, :codebase, fn ->
      with {:ok, codebase} <- Codebases.read(project), do: {:ok, %{codebase: codebase}}
    end)
  end

  defp toggle(open, key) do
    if MapSet.member?(open, key), do: MapSet.delete(open, key), else: MapSet.put(open, key)
  end

  defp without_record(codebase) do
    with {:ok, intents} <- codebase.without_record, do: {:ok, Overview.without_record(intents)}
  end

  defp reading?(codebase), do: codebase.loading != nil

  defp status(codebase) do
    cond do
      reading?(codebase) -> "Reading what is recorded in the codebase."
      codebase.ok? and is_nil(codebase.failed) -> "The codebase has been read."
      true -> ""
    end
  end

  defp failure({:error, reason}) when is_binary(reason), do: reason

  defp failure(_crash),
    do: "Something went wrong while it was being read. The server log says what."
end
