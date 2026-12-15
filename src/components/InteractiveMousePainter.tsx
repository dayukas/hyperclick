import { memo } from 'react';
import type { StudioTheme } from '../core/theme';
import type { ClickButton } from '../core/types';

interface InteractiveMousePainterProps {
  selectedButton: ClickButton;
  theme?: StudioTheme;
  onSelectButton: (button: ClickButton) => void;
}

export const InteractiveMousePainter = memo(function InteractiveMousePainter({
  selectedButton,
  theme = 'glass',
  onSelectButton,
}: InteractiveMousePainterProps) {
  const isLeft = selectedButton === 'left';
  const isMiddle = selectedButton === 'middle';
  const isRight = selectedButton === 'right';
  const isX1 = selectedButton === 'x1';
  const isX2 = selectedButton === 'x2';
  const isGlass = theme === 'glass';

  return (
    <div className="flex items-center justify-center">
      <svg
        viewBox="0 0 180 228"
        className={`h-44 w-36 select-none transition-transform duration-200 ease-out hover:scale-[1.02] ${
          isGlass
            ? 'drop-shadow-[0_18px_28px_rgba(8,145,178,0.16)]'
            : 'drop-shadow-[0_14px_24px_rgba(0,0,0,0.65)]'
        }`}
        role="group"
        aria-label="Interactive mouse button diagram"
      >
        <defs>
          <linearGradient id="hc-shell-grad" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stopColor={isGlass ? '#1e2230' : '#181820'} />
            <stop offset="55%" stopColor={isGlass ? '#131620' : '#101015'} />
            <stop offset="100%" stopColor="#0a0a0e" />
          </linearGradient>
          <linearGradient id="hc-paddle-idle" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stopColor={isGlass ? '#262b3b' : '#20202a'} />
            <stop offset="100%" stopColor={isGlass ? '#171a24' : '#14141b'} />
          </linearGradient>
        </defs>

        {/* Ground Pad Shadow */}
        <ellipse cx="94" cy="213" rx="48" ry="8" fill="#040406" opacity={isGlass ? '0.75' : '0.85'} />

        {/* Ergonomic Hourglass Outer Shell */}
        <path
          d="M 94 13 C 122 13, 146 25, 148 64 C 149 85, 143 102, 143 122 C 143 144, 148 164, 143 185 C 137 204, 118 214, 94 214 C 70 214, 51 204, 45 185 C 40 164, 45 144, 45 122 C 45 102, 39 85, 40 64 C 42 25, 66 13, 94 13 Z"
          fill="url(#hc-shell-grad)"
          stroke={isGlass ? '#353c4f' : '#2c2c38'}
          strokeWidth="1.6"
        />

        {/* Subtle Top Rim Highlight */}
        <path
          d="M 52 24 C 66 17, 122 17, 136 24"
          fill="none"
          stroke={isGlass ? '#4b556e' : '#3b3b4a'}
          strokeWidth="1"
          strokeLinecap="round"
        />

        {/* Sculpted Palm Deck & Y-Seam */}
        <path
          d="M 43 99 Q 64 106 81 97 L 81 86 Q 94 92 107 86 L 107 97 Q 124 106 145 99"
          fill="none"
          stroke={isGlass ? '#303647' : '#272732'}
          strokeWidth="1.25"
          strokeLinecap="round"
        />

        {/* Recessed Wheel Bay */}
        <rect
          x="80"
          y="25"
          width="28"
          height="62"
          rx="12"
          fill="#07070a"
          stroke={isGlass ? '#2a3040' : '#22222c'}
          strokeWidth="1"
        />

        {/* Subtle Tail LED Accent */}
        <path
          d="M 74 198 Q 94 203 114 198"
          fill="none"
          stroke={isGlass ? '#22d3ee' : '#0e7490'}
          strokeOpacity={isGlass ? '0.65' : '1'}
          strokeWidth="2.2"
          strokeLinecap="round"
        />

        {/* Left Click Paddle */}
        <g
          role="button"
          tabIndex={0}
          aria-label="Select Left Mouse Button"
          aria-pressed={isLeft}
          onClick={() => onSelectButton('left')}
          onKeyDown={(e) => {
            if (e.key === 'Enter' || e.key === ' ') {
              e.preventDefault();
              onSelectButton('left');
            }
          }}
          className="cursor-pointer focus:outline-none transition-opacity duration-150 hover:opacity-90"
        >
          <path
            d="M 45 63 C 46 31, 63 19, 86 19 L 86 27 C 81 29, 79 34, 79 42 L 79 72 C 79 81, 81 86, 86 88 L 86 94 Q 63 100 44 93 C 43 83, 44 73, 45 63 Z"
            fill={isLeft ? '#22d3ee' : 'url(#hc-paddle-idle)'}
            stroke={isLeft ? '#a5f3fc' : isGlass ? '#464e64' : '#3a3a48'}
            strokeWidth="1.4"
          />
          <text
            x="63"
            y="63"
            textAnchor="middle"
            fill={isLeft ? '#09090b' : '#b4b4c0'}
            fontSize="11.5"
            fontFamily="JetBrains Mono, monospace"
            fontWeight="700"
          >
            L
          </text>
        </g>

        {/* Right Click Paddle */}
        <g
          role="button"
          tabIndex={0}
          aria-label="Select Right Mouse Button"
          aria-pressed={isRight}
          onClick={() => onSelectButton('right')}
          onKeyDown={(e) => {
            if (e.key === 'Enter' || e.key === ' ') {
              e.preventDefault();
              onSelectButton('right');
            }
          }}
          className="cursor-pointer focus:outline-none transition-opacity duration-150 hover:opacity-90"
        >
          <path
            d="M 102 19 C 125 19, 142 31, 143 63 C 144 73, 145 83, 144 93 Q 125 100 102 94 L 102 88 C 107 86, 109 81, 109 72 L 109 42 C 109 34, 107 29, 102 27 Z"
            fill={isRight ? '#22d3ee' : 'url(#hc-paddle-idle)'}
            stroke={isRight ? '#a5f3fc' : isGlass ? '#464e64' : '#3a3a48'}
            strokeWidth="1.4"
          />
          <text
            x="125"
            y="63"
            textAnchor="middle"
            fill={isRight ? '#09090b' : '#b4b4c0'}
            fontSize="11.5"
            fontFamily="JetBrains Mono, monospace"
            fontWeight="700"
          >
            R
          </text>
        </g>

        {/* Knurled Scroll Wheel (Middle Click) */}
        <g
          role="button"
          tabIndex={0}
          aria-label="Select Middle Mouse Button"
          aria-pressed={isMiddle}
          onClick={() => onSelectButton('middle')}
          onKeyDown={(e) => {
            if (e.key === 'Enter' || e.key === ' ') {
              e.preventDefault();
              onSelectButton('middle');
            }
          }}
          className="cursor-pointer focus:outline-none transition-opacity duration-150 hover:opacity-90"
        >
          <rect
            x="86"
            y="32"
            width="16"
            height="46"
            rx="6"
            fill={isMiddle ? '#22d3ee' : isGlass ? '#202432' : '#1b1b24'}
            stroke={isMiddle ? '#a5f3fc' : isGlass ? '#535c74' : '#4a4a5a'}
            strokeWidth="1.4"
          />
          {[41, 48, 55, 62, 69].map((ry) => (
            <line
              key={ry}
              x1="89.5"
              y1={ry}
              x2="98.5"
              y2={ry}
              stroke={isMiddle ? '#09090b' : '#646476'}
              strokeWidth="1.4"
              strokeLinecap="round"
            />
          ))}
        </g>

        {/* Flush Left-Flank Thumb Shelf + Side Buttons X2 & X1 */}
        <path
          d="M 41 96 C 34 106, 33 145, 42 158"
          fill="none"
          stroke={isGlass ? '#303647' : '#272734'}
          strokeWidth="1.2"
        />

        <g
          role="button"
          tabIndex={0}
          aria-label="Select Side Button X2"
          aria-pressed={isX2}
          onClick={() => onSelectButton('x2')}
          onKeyDown={(e) => {
            if (e.key === 'Enter' || e.key === ' ') {
              e.preventDefault();
              onSelectButton('x2');
            }
          }}
          className="cursor-pointer focus:outline-none transition-opacity duration-150 hover:opacity-90"
        >
          <path
            d="M 35 101 L 43 99 L 43 125 L 34 123 C 33 115, 33 108, 35 101 Z"
            fill={isX2 ? '#22d3ee' : isGlass ? '#1e2230' : '#191922'}
            stroke={isX2 ? '#a5f3fc' : isGlass ? '#464e64' : '#3e3e4d'}
            strokeWidth="1.3"
          />
          <text
            x="38.5"
            y="115.5"
            textAnchor="middle"
            fill={isX2 ? '#09090b' : '#a1a1aa'}
            fontSize="8.5"
            fontFamily="JetBrains Mono, monospace"
            fontWeight="700"
          >
            2
          </text>
        </g>

        <g
          role="button"
          tabIndex={0}
          aria-label="Select Side Button X1"
          aria-pressed={isX1}
          onClick={() => onSelectButton('x1')}
          onKeyDown={(e) => {
            if (e.key === 'Enter' || e.key === ' ') {
              e.preventDefault();
              onSelectButton('x1');
            }
          }}
          className="cursor-pointer focus:outline-none transition-opacity duration-150 hover:opacity-90"
        >
          <path
            d="M 34 129 L 43 129 L 43 155 L 36 153 C 34 146, 33 137, 34 129 Z"
            fill={isX1 ? '#22d3ee' : isGlass ? '#1e2230' : '#191922'}
            stroke={isX1 ? '#a5f3fc' : isGlass ? '#464e64' : '#3e3e4d'}
            strokeWidth="1.3"
          />
          <text
            x="38.5"
            y="145.5"
            textAnchor="middle"
            fill={isX1 ? '#09090b' : '#a1a1aa'}
            fontSize="8.5"
            fontFamily="JetBrains Mono, monospace"
            fontWeight="700"
          >
            1
          </text>
        </g>
      </svg>
    </div>
  );
});
