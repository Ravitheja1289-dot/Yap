import React, { useState, useEffect } from 'react';
import { ArrowRight } from 'lucide-react';

interface HeroBannerProps {
  onGetStarted?: () => void;
  theme?: 'dark' | 'light';
}

/**
 * HeroBanner - High-contrast monochrome onboarding hero card.
 *
 * Matching the exact screenshot design:
 * - Card background: Dynamic solid monochrome surface with crisp borders
 * - Headline: "Try Yap in another app"
 * - Subtitle: "Yap works anywhere you type."
 * - Action Button: "Get started" with animated target indicator dot
 * - Right graphic: Sleek minimalist workstation / laptop illustration adapting to theme
 * - Zero gradients, crisp borders, Poppins typography
 */
export const HeroBanner: React.FC<HeroBannerProps> = ({ onGetStarted, theme: propTheme }) => {
  const [isDark, setIsDark] = useState<boolean>(() => {
    if (propTheme) return propTheme === 'dark';
    if (typeof document !== 'undefined') {
      return document.documentElement.classList.contains('dark');
    }
    return true;
  });

  useEffect(() => {
    if (propTheme) {
      setIsDark(propTheme === 'dark');
      return;
    }
    const checkDark = () => {
      setIsDark(document.documentElement.classList.contains('dark'));
    };
    checkDark();
    const observer = new MutationObserver(checkDark);
    observer.observe(document.documentElement, {
      attributes: true,
      attributeFilter: ['class'],
    });
    return () => observer.disconnect();
  }, [propTheme]);

  return (
    <div className="w-full bg-yap-card border border-yap-border rounded-2xl p-6 sm:p-7 relative overflow-hidden flex flex-col md:flex-row items-center justify-between gap-6 shadow-sm transition-colors">
      {/* Left content area */}
      <div className="flex-1 space-y-4 max-w-lg z-10">
        <div className="space-y-1.5">
          <h2 className="text-xl sm:text-2xl font-semibold text-yap-text tracking-tight">
            Try Yap in another app
          </h2>
          <p className="text-sm text-yap-text-muted font-normal leading-relaxed">
            Yap works anywhere you type.
          </p>
        </div>

        <div>
          <button
            onClick={onGetStarted}
            className="inline-flex items-center gap-2.5 px-4 py-2.5 rounded-xl bg-yap-badge-bg hover:opacity-90 text-yap-badge-text font-medium text-xs tracking-wide transition-all duration-150 active:scale-[0.98] shadow-sm group"
          >
            {/* Animated target dot / circle */}
            <span className="relative flex h-2 w-2">
              <span className="animate-ping absolute inline-flex h-full w-full rounded-full bg-yap-badge-text opacity-75" />
              <span className="relative inline-flex rounded-full h-2 w-2 bg-yap-badge-text" />
            </span>
            <span>Get started</span>
            <ArrowRight className="w-3.5 h-3.5 transition-transform duration-200 group-hover:translate-x-0.5" />
          </button>
        </div>
      </div>

      {/* Right Graphic: Sleek Minimalist Laptop / Workstation SVG */}
      <div className="flex-shrink-0 w-full md:w-64 h-36 sm:h-40 flex items-center justify-center relative">
        <svg
          viewBox="0 0 260 160"
          fill="none"
          xmlns="http://www.w3.org/2000/svg"
          className="w-full h-full max-w-[260px] drop-shadow-md select-none transition-all duration-200"
        >
          {/* Ambient base shadow */}
          <ellipse
            cx="130"
            cy="148"
            rx="100"
            ry="8"
            fill="#000000"
            fillOpacity={isDark ? 0.45 : 0.08}
          />

          {/* Laptop Base Stand / Bottom Plate */}
          <path
            d="M20 138 C20 136 24 135 30 135 L230 135 C236 135 240 136 240 138 L232 144 C230 145 227 146 220 146 L40 146 C33 146 30 145 28 144 Z"
            fill={isDark ? '#1c1c1f' : '#e4e4e7'}
            stroke={isDark ? '#27272a' : '#d4d4d8'}
            strokeWidth="1"
          />

          {/* Trackpad */}
          <rect
            x="110"
            y="136"
            width="40"
            height="5"
            rx="1.5"
            fill={isDark ? '#121214' : '#ffffff'}
            stroke={isDark ? '#27272a' : '#d4d4d8'}
            strokeWidth="0.5"
          />

          {/* Laptop Top Case / Screen Backing */}
          <rect
            x="38"
            y="18"
            width="184"
            height="116"
            rx="8"
            fill={isDark ? '#18181b' : '#f4f4f5'}
            stroke={isDark ? '#27272a' : '#d4d4d8'}
            strokeWidth="1.2"
          />

          {/* Display Bezel Outer */}
          <rect
            x="42"
            y="22"
            width="176"
            height="108"
            rx="5"
            fill={isDark ? '#09090b' : '#e4e4e7'}
            stroke={isDark ? '#222225' : '#d4d4d8'}
            strokeWidth="1"
          />

          {/* Webcam dot */}
          <circle cx="130" cy="26" r="1.2" fill={isDark ? '#3f3f46' : '#a1a1aa'} />

          {/* Display Inner Screen */}
          <rect
            x="48"
            y="31"
            width="164"
            height="93"
            rx="3"
            fill={isDark ? '#121214' : '#ffffff'}
          />

          {/* Mockup UI Inside Screen */}
          {/* Top Window Dots */}
          <circle cx="56" cy="38" r="2" fill={isDark ? '#27272a' : '#d4d4d8'} />
          <circle cx="63" cy="38" r="2" fill={isDark ? '#27272a' : '#d4d4d8'} />
          <circle cx="70" cy="38" r="2" fill={isDark ? '#27272a' : '#d4d4d8'} />

          {/* Mock Document / Text Lines */}
          <rect
            x="56"
            y="48"
            width="55"
            height="4"
            rx="2"
            fill={isDark ? '#f4f4f5' : '#09090b'}
          />
          <rect
            x="56"
            y="58"
            width="105"
            height="3"
            rx="1.5"
            fill={isDark ? '#3f3f46' : '#a1a1aa'}
          />
          <rect
            x="56"
            y="66"
            width="90"
            height="3"
            rx="1.5"
            fill={isDark ? '#27272a' : '#d4d4d8'}
          />
          <rect
            x="56"
            y="74"
            width="75"
            height="3"
            rx="1.5"
            fill={isDark ? '#27272a' : '#e4e4e7'}
          />

          {/* Yap Floating HUD Mockup in screen center */}
          <rect
            x="85"
            y="88"
            width="90"
            height="24"
            rx="12"
            fill={isDark ? '#09090b' : '#ffffff'}
            stroke={isDark ? '#3f3f46' : '#d4d4d8'}
            strokeWidth="1"
          />
          {/* Waveform indicator bars inside HUD */}
          <line
            x1="97"
            y1="100"
            x2="97"
            y2="100"
            stroke={isDark ? '#f4f4f5' : '#09090b'}
            strokeWidth="2.5"
            strokeLinecap="round"
          />
          <line
            x1="103"
            y1="96"
            x2="103"
            y2="104"
            stroke={isDark ? '#f4f4f5' : '#09090b'}
            strokeWidth="2.5"
            strokeLinecap="round"
          />
          <line
            x1="109"
            y1="94"
            x2="109"
            y2="106"
            stroke={isDark ? '#f4f4f5' : '#09090b'}
            strokeWidth="2.5"
            strokeLinecap="round"
          />
          <line
            x1="115"
            y1="97"
            x2="115"
            y2="103"
            stroke={isDark ? '#f4f4f5' : '#09090b'}
            strokeWidth="2.5"
            strokeLinecap="round"
          />
          {/* "Yap" text inside mockup pill */}
          <text
            x="126"
            y="103"
            fill={isDark ? '#f4f4f5' : '#09090b'}
            fontSize="8"
            fontFamily="Poppins, sans-serif"
            fontWeight="600"
            letterSpacing="0.5"
          >
            Yap
          </text>
        </svg>
      </div>
    </div>
  );
};
