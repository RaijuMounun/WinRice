import { useEffect, useState } from "react";
import Titlebar from "./components/Titlebar";
import Sidebar from "./components/Sidebar";
import ThemeCard from "./components/ThemeCard";
import { useTheme } from "./contexts/ThemeContext";
import { getCurrentWindow } from '@tauri-apps/api/window';

const MOCK_THEMES = [
  {
    id: 1,
    name: "Midnight Tokyo",
    author: "NekoRice",
    image: "https://images.unsplash.com/photo-1540959733332-eab4deabeeaf?q=80&w=600&auto=format&fit=crop",
    colors: ["#0f172a", "#1e1b4b", "#6d28d9", "#c084fc", "#f8fafc"],
    active: true,
  },
  {
    id: 2,
    name: "Forest Haven",
    author: "ElvenTech",
    image: "https://images.unsplash.com/photo-1473448912268-2022ce9509d8?q=80&w=600&auto=format&fit=crop",
    colors: ["#052e16", "#14532d", "#16a34a", "#86efac", "#f0fdf4"],
    active: false,
  },
  {
    id: 3,
    name: "Cyberpunk Red",
    author: "Edgerunner",
    image: "https://images.unsplash.com/photo-1555680202-c86f0e12f086?q=80&w=600&auto=format&fit=crop",
    colors: ["#450a0a", "#7f1d1d", "#dc2626", "#fca5a5", "#fef2f2"],
    active: false,
  },
  {
    id: 4,
    name: "Ocean Depths",
    author: "AquaCoder",
    image: "https://images.unsplash.com/photo-1518837695005-2083093ee35b?q=80&w=600&auto=format&fit=crop",
    colors: ["#082f49", "#0369a1", "#0284c7", "#7dd3fc", "#f0f9ff"],
    active: false,
  },
  {
    id: 5,
    name: "Solar Flare",
    author: "StarGazer",
    image: "https://images.unsplash.com/photo-1533134486753-c833f0eddebd?q=80&w=600&auto=format&fit=crop",
    colors: ["#451a03", "#9a3412", "#ea580c", "#fdba74", "#fff7ed"],
    active: false,
  },
  {
    id: 6,
    name: "Nordic Minimal",
    author: "IceBjorn",
    image: "https://images.unsplash.com/photo-1490730141103-6cac27aaab94?q=80&w=600&auto=format&fit=crop",
    colors: ["#2e3440", "#3b4252", "#434c5e", "#d8dee9", "#eceff4"],
    active: false,
  }
];

function App() {
  const { themeState, setTheme, error, loading } = useTheme();
  const [hasShown, setHasShown] = useState(false);

  useEffect(() => {
    if (!loading && !hasShown) {
      const isTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
      if (isTauri) {
        getCurrentWindow().show().catch(console.error);
      }
      setHasShown(true);
    }
  }, [loading, hasShown]);

  return (
    <div className="h-screen w-screen flex flex-col bg-zinc-950 overflow-hidden font-sans text-zinc-100">
      <Titlebar />
      
      <div className="flex-1 flex pt-10 h-full overflow-hidden">
        <Sidebar />
        
        <main className="flex-1 overflow-y-auto bg-zinc-950/50">
          <div className="p-8 max-w-[1600px] mx-auto">
            <header className="mb-10">
              <h1 className="text-3xl font-bold text-zinc-100 tracking-tight">Theme Manager</h1>
              <p className="text-zinc-500 mt-2 text-sm">Discover, manage, and apply custom themes to your workspace.</p>
              {error && (
                <div className="mt-4 p-4 bg-red-900/50 border border-red-500/50 text-red-200 rounded-xl">
                  {error}
                </div>
              )}
            </header>

            <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4 gap-6 pb-20">
              {MOCK_THEMES.map((theme) => (
                <ThemeCard 
                  key={theme.id}
                  name={theme.name}
                  author={theme.author}
                  image={theme.image}
                  colors={theme.colors}
                  active={themeState?.current_theme === theme.name}
                  onApply={() => setTheme(theme.name)}
                />
              ))}
            </div>
          </div>
        </main>
      </div>
    </div>
  );
}

export default App;
