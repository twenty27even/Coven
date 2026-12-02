import { useEffect, useState } from "react";
import { Routes, Route, Navigate } from "react-router-dom";
import Sidebar from "./components/Sidebar";
import ChatPage from "./pages/ChatPage";
import GraphPage from "./pages/GraphPage";
import MemoryPage from "./pages/MemoryPage";
import SettingsPage from "./pages/SettingsPage";
import PermissionDialog from "./components/PermissionDialog";
import Onboarding from "./components/Onboarding";
import { onPermissionRequest, PermissionPrompt } from "./lib/api";
import { TooltipProvider } from "@/components/ui/tooltip";
import { initTheme, useTheme } from "./lib/theme";

export default function App() {
  const { userName, setUserName } = useTheme();
  const [prompt, setPrompt] = useState<PermissionPrompt | null>(null);
  const [queue, setQueue] = useState<PermissionPrompt[]>([]);

  useEffect(() => {
    initTheme();
    let unlisten: (() => void) | undefined;
    onPermissionRequest((p) => {
      setPrompt((curr) => {
        if (curr) { setQueue((q) => [...q, p]); return curr; }
        return p;
      });
    }).then((fn) => (unlisten = fn));
    return () => unlisten?.();
  }, []);

  const handleClose = () => {
    setQueue((q) => {
      if (q.length > 0) { setPrompt(q[0]); return q.slice(1); }
      setPrompt(null);
      return q;
    });
  };

  return (
    <TooltipProvider>
      <div className="flex h-screen w-screen overflow-hidden bg-background text-foreground relative">
        {/* Если имя не задано — показываем онбординг */}
        {!userName && <Onboarding onComplete={(name) => setUserName(name)} />}

        <Sidebar />
        <main className="flex-1 min-w-0 flex flex-col relative z-10">
          <Routes>
            <Route path="/" element={<Navigate to="/chat" replace />} />
            <Route path="/chat" element={<ChatPage />} />
            <Route path="/chat/:id" element={<ChatPage />} />
            <Route path="/graph" element={<GraphPage />} />
            <Route path="/memory" element={<MemoryPage />} />
            <Route path="/settings" element={<SettingsPage />} />
          </Routes>
        </main>
        {prompt && <PermissionDialog prompt={prompt} onClose={handleClose} />}
      </div>
    </TooltipProvider>
  );
}