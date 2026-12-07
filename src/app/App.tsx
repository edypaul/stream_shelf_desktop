import { useEffect, useState } from "react";
import { RouterProvider } from "react-router";
import { RecoveryScreen } from "../components/RecoveryScreen";
import { useAppStatusStore } from "../stores/appStatusStore";
import { createAppRouter } from "./router";

function LoadingScreen() {
  return (
    <div className="flex h-full items-center justify-center" aria-busy="true">
      <p className="text-muted">Starting StreamShelf…</p>
    </div>
  );
}

/** Gate: recovery screen if local data is unusable, otherwise the routed shell. */
export function App() {
  const { status, loadError, load } = useAppStatusStore();
  const [router] = useState(createAppRouter);

  useEffect(() => {
    void load();
  }, [load]);

  if (loadError) return <RecoveryScreen message={loadError} />;
  if (!status) return <LoadingScreen />;
  if (status.dataStore.state === "error") {
    return (
      <RecoveryScreen message={status.dataStore.message} recovery={status.dataStore.recovery} />
    );
  }
  return <RouterProvider router={router} />;
}
