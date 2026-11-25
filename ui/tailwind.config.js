/** @type {import('tailwindcss').Config} */
export default {
  darkMode: 'class',
  content: [
    "./index.html",
    "./src/**/*.{js,ts,jsx,tsx}",
  ],
  theme: {
    extend: {
      fontFamily: {
        sans: ['Poppins', 'sans-serif'],
        poppins: ['Poppins', 'sans-serif'],
      },
      colors: {
        yap: {
          bg: 'var(--yap-bg)',
          sidebar: 'var(--yap-sidebar)',
          card: 'var(--yap-card)',
          'card-hover': 'var(--yap-card-hover)',
          border: 'var(--yap-border)',
          text: 'var(--yap-text)',
          'text-muted': 'var(--yap-text-muted)',
          'text-dim': 'var(--yap-text-dim)',
          'badge-bg': 'var(--yap-badge-bg)',
          'badge-text': 'var(--yap-badge-text)',
          'input-bg': 'var(--yap-input-bg)',
          'input-border': 'var(--yap-input-border)',
        },
        zinc: {
          950: '#09090b',
          900: '#121214',
          850: '#161618',
          800: '#222225',
          700: '#27272a',
          600: '#52525b',
          500: '#71717a',
          400: '#a1a1aa',
          300: '#d4d4d8',
          200: '#e4e4e7',
          100: '#f4f4f5',
          50: '#fafafa',
        },
        hud: {
          black: '#000000',
          dark: '#09090b',
          card: '#121214',
          cardElevated: '#161618',
          borderSubtle: '#222225',
          border: '#27272a',
          text: '#f4f4f5',
          muted: '#a1a1aa',
          subtle: '#71717a',
        },
      },
      animation: {
        'pulse-recording': 'pulse-recording 1.2s infinite ease-in-out',
        'fade-in': 'fadeIn 0.2s cubic-bezier(0.16, 1, 0.3, 1)',
        'scale-in': 'scaleIn 0.25s cubic-bezier(0.16, 1, 0.3, 1)',
      },
      keyframes: {
        'pulse-recording': {
          '0%, 100%': { transform: 'scale(1)', opacity: '1' },
          '50%': { transform: 'scale(1.18)', opacity: '0.75' },
        },
        fadeIn: {
          '0%': { opacity: '0' },
          '100%': { opacity: '1' },
        },
        scaleIn: {
          '0%': { opacity: '0', transform: 'scale(0.95)' },
          '100%': { opacity: '1', transform: 'scale(1)' },
        },
      },
      backdropBlur: {
        xs: '2px',
      },
    },
  },
  plugins: [],
};
