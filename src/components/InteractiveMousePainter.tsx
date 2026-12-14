import { memo } from 'react';
import type { ClickButton } from '../core/types';

interface InteractiveMousePainterProps {
  selectedButton: ClickButton;
  onSelectButton: (button: ClickButton) => void;
}

export const InteractiveMousePainter = memo(function InteractiveMousePainter({
  selectedButton,
  onSelectButton,
}: InteractiveMousePainterProps) {
  const isLeft = selectedButton === 'left';
  const isMiddle = selectedButton === 'middle';
  const isRight = selectedButton === 'right';
  const isX1 = selectedButton === 'x1';
  const isX2 = selectedButton === 'x2';

  return (
    <div className="flex items-center justify-center">
      <svg
        viewBox="0 0 180 224"
        className="h-44 w-36 select-none"
        role="group"
        aria-label="Interactive mouse button diagram"
      >
        {/* Ergonomic Tapered Shell */}
        <path
          d="M 32 70 C 32 30, 54 14, 90 14 C 126 14, 148 30, 148 70 L 146 154 C 145 192, 122 212, 90 212 C 58 212, 35 192, 34 154 C 31 128, 30 98, 32 70 Z"
          fill="#09090b"
          stroke="#27272a"
          strokeWidth="1.75"
        />

        {/* Palm Bridge Seam */}
        <path
          d="M 35 97 Q 90 104 145 97"
          fill="none"
          stroke="#27272a"
          strokeWidth="1.25"
        />

        {/* Left Click Button */}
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
          className="cursor-pointer focus:outline-none"
        >
          <path
            d="M 37 68 C 37 35, 55 20, 84 19 L 84 91 Q 59 95 37 90 Z"
            fill={isLeft ? '#22d3ee' : '#141418'}
            stroke={isLeft ? '#a5f3fc' : '#3f3f46'}
            strokeWidth="1.5"
          />
          <text
            x="59"
            y="60"
            textAnchor="middle"
            fill={isLeft ? '#09090b' : '#a1a1aa'}
            fontSize="11"
            fontFamily="JetBrains Mono, monospace"
            fontWeight="700"
          >
            L
          </text>
        </g>

        {/* Right Click Button */}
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
          className="cursor-pointer focus:outline-none"
        >
          <path
            d="M 96 19 C 125 20, 143 35, 143 68 L 143 90 Q 121 95 96 91 Z"
            fill={isRight ? '#22d3ee' : '#141418'}
            stroke={isRight ? '#a5f3fc' : '#3f3f46'}
            strokeWidth="1.5"
          />
          <text
            x="121"
            y="60"
            textAnchor="middle"
            fill={isRight ? '#09090b' : '#a1a1aa'}
            fontSize="11"
            fontFamily="JetBrains Mono, monospace"
            fontWeight="700"
          >
            R
          </text>
        </g>

        {/* Middle Scroll Wheel */}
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
          className="cursor-pointer focus:outline-none"
        >
          <rect
            x="81"
            y="29"
            width="18"
            height="46"
            rx="7"
            fill={isMiddle ? '#22d3ee' : '#18181b'}
            stroke={isMiddle ? '#a5f3fc' : '#52525b'}
            strokeWidth="1.5"
          />
          <line
            x1="86"
            y1="42"
            x2="94"
            y2="42"
            stroke={isMiddle ? '#09090b' : '#71717a'}
            strokeWidth="1.5"
            strokeLinecap="round"
          />
          <line
            x1="86"
            y1="52"
            x2="94"
            y2="52"
            stroke={isMiddle ? '#09090b' : '#71717a'}
            strokeWidth="1.5"
            strokeLinecap="round"
          />
          <line
            x1="86"
            y1="62"
            x2="94"
            y2="62"
            stroke={isMiddle ? '#09090b' : '#71717a'}
            strokeWidth="1.5"
            strokeLinecap="round"
          />
        </g>

        {/* Side Thumb Button X2 */}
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
          className="cursor-pointer focus:outline-none"
        >
          <rect
            x="18"
            y="98"
            width="14"
            height="28"
            rx="4"
            fill={isX2 ? '#22d3ee' : '#18181b'}
            stroke={isX2 ? '#a5f3fc' : '#3f3f46'}
            strokeWidth="1.5"
          />
          <text
            x="25"
            y="116"
            textAnchor="middle"
            fill={isX2 ? '#09090b' : '#a1a1aa'}
            fontSize="9"
            fontFamily="JetBrains Mono, monospace"
            fontWeight="700"
          >
            2
          </text>
        </g>

        {/* Side Thumb Button X1 */}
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
          className="cursor-pointer focus:outline-none"
        >
          <rect
            x="18"
            y="132"
            width="14"
            height="28"
            rx="4"
            fill={isX1 ? '#22d3ee' : '#18181b'}
            stroke={isX1 ? '#a5f3fc' : '#3f3f46'}
            strokeWidth="1.5"
          />
          <text
            x="25"
            y="150"
            textAnchor="middle"
            fill={isX1 ? '#09090b' : '#a1a1aa'}
            fontSize="9"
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
