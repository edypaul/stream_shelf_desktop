import { useEffect, useState } from "react";
import { RouterProvider } from "react-router";
import { ErrorScreen } from "../components/ErrorScreen";
import { useAppStatusStore } from "../stores/appStatusStore";
import { createAppRouter } from "./router";

function LoadingScreen() {
  return (
    <div className="flex h-full items-center justify-center" aria-busy="true">
      <p className="text-muted">Starting StreamShelf…</p>
    </div>
  );
}

/** Gate: error screen if local data is unusable, otherwise the routed shell. */
export function App() {
  const { status, loadError, load } = useAppStatusStore();
  const [router] = useState(createAppRouter);

  useEffect(() => {
    void load();
  }, [load]);

  if (loadError) return <ErrorScreen message={loadError} dataDir={null} />;
  if (!status) return <LoadingScreen />;
  if (status.dataStore.state === "error") {
    return <ErrorScreen message={status.dataStore.message} dataDir={status.dataDir} />;
  }
  return <RouterProvider router={router} />;
}
