import React from 'react';
import ReactDOM from 'react-dom/client';
import App from './App';
import './styles/glassmorphism.css';

const rootElement = document.getElementById('root');

if (!rootElement) {
  throw new Error('Fatal: Failed to locate root element in document.');
}

ReactDOM.createRoot(rootElement).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>
);
