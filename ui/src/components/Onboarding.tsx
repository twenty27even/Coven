import { useState } from "react";
import { Sparkles, ArrowRight } from "lucide-react";
import { useTheme, Theme } from "../lib/theme";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { cn } from "@/lib/utils";

export default function Onboarding({ onComplete }: { onComplete: (name: string) => void }) {
  const [name, setName] = useState("");
  const { theme, setTheme } = useTheme();

  const handleComplete = () => {
    if (name.trim()) {
      onComplete(name.trim());
    }
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-background/80 backdrop-blur-md p-4">
      <div className="w-full max-w-lg glass-panel rounded-2xl p-8 space-y-8 animate-in fade-in zoom-in duration-500">
        
        {/* Логотип и приветствие */}
        <div className="text-center space-y-2">
          <div className="inline-flex items-center justify-center w-12 h-12 rounded-xl bg-primary/10 mb-2">
            <Sparkles className="w-6 h-6 text-primary" />
          </div>
          <h1 className="text-2xl font-semibold tracking-tight">Добро пожаловать в Coven</h1>
          <p className="text-sm text-muted-foreground">Давайте настроим рабочее пространство под вас</p>
        </div>

        {/* Имя */}
        <div className="space-y-2">
          <Label className="text-sm font-medium">Как к вам обращаться?</Label>
          <Input 
            placeholder="Введите ваше имя..." 
            value={name} 
            onChange={(e) => setName(e.target.value)}
            className="h-10 text-sm bg-input border-border"
            autoFocus
          />
        </div>

        {/* Выбор темы */}
        <div className="space-y-3">
          <Label className="text-sm font-medium">Выберите тему</Label>
          <div className="grid grid-cols-3 gap-3">
            {[
              { id: "dark", label: "Obsidian", bg: "#09090b", fg: "#fafafa" },
              { id: "light", label: "Porcelain", bg: "#f8fafc", fg: "#0f172a" },
              { id: "midnight", label: "Midnight", bg: "#0f172a", fg: "#f8fafc" },
            ].map((t) => (
              <button
                key={t.id}
                onClick={() => setTheme(t.id as Theme)}
                className={cn(
                  "flex flex-col items-center gap-2 p-3 rounded-xl border-2 transition-all",
                  theme === t.id ? "border-primary bg-primary/5" : "border-border hover:border-muted-foreground"
                )}
              >
                <div 
                  className="w-full h-12 rounded-md border border-white/10 flex items-center justify-center"
                  style={{ backgroundColor: t.bg, color: t.fg }}
                >
                  <span className="text-[10px] font-medium">Aa</span>
                </div>
                <span className={cn("text-xs font-medium", theme === t.id ? "text-primary" : "text-muted-foreground")}>
                  {t.label}
                </span>
              </button>
            ))}
          </div>
        </div>

        {/* Кнопка завершения */}
        <Button 
          onClick={handleComplete} 
          disabled={!name.trim()} 
          className="w-full h-10 text-sm bg-primary hover:bg-primary/90 text-primary-foreground"
        >
          Начать работу
          <ArrowRight className="w-4 h-4 ml-2" />
        </Button>
      </div>
    </div>
  );
}