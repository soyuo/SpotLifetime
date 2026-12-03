import { useQuery } from "@tanstack/react-query";
import { invoke } from "@tauri-apps/api/core";

type RuntimeInfo = {
  appName: string;
  storage: "sqlite";
  mode: "local-first";
};

function App() {
  const runtime = useQuery({
    queryKey: ["desktop-runtime"],
    queryFn: () => invoke<RuntimeInfo>("desktop_runtime"),
    retry: false,
  });

  return (
    <main className="grid min-h-screen place-items-center bg-zinc-950 p-8 text-zinc-100">
      <section className="w-full max-w-xl rounded-2xl border border-zinc-800 bg-zinc-900 p-8 shadow-xl">
        <p className="text-sm font-medium tracking-wide text-emerald-400">SPOTLIFETIME</p>
        <h1 className="mt-3 text-3xl font-semibold">Your listening history, privately.</h1>
        <p className="mt-3 leading-7 text-zinc-400">
          A local-first home for your complete Spotify listening history.
        </p>
        <div className="mt-8 rounded-xl bg-zinc-950 p-4 text-sm text-zinc-400" aria-live="polite">
          {runtime.isPending && "Connecting to the local app…"}
          {runtime.isError && "Desktop runtime is unavailable in browser preview."}
          {runtime.data && `${runtime.data.appName} · ${runtime.data.storage} · ${runtime.data.mode}`}
        </div>
      </section>
    </main>
  );
}

export default App;
