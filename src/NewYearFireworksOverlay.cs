using System;
using System.Collections.Generic;
using System.Windows;
using System.Windows.Media;

namespace PplLauncher
{
    /// <summary>
    /// High-FPS lightweight New Year fireworks overlay launching rockets and sparkling
    /// radial bursts from BOTH the left and right edges of the launcher window.
    /// Zero CPU overhead when inactive; non-hit-testable so UI remains 100% interactive.
    /// </summary>
    public class NewYearFireworksOverlay : FrameworkElement
    {
        private class Rocket
        {
            public double X;
            public double Y;
            public double Vx;
            public double Vy;
            public double TargetY;
            public int ColorIndex;
            public int TrailCount;
            public double[] TrailX = new double[10];
            public double[] TrailY = new double[10];
        }

        private class Spark
        {
            public double X;
            public double Y;
            public double PrevX;
            public double PrevY;
            public double Vx;
            public double Vy;
            public double Life;
            public double MaxLife;
            public double Size;
            public int ColorIndex;
            public bool Twinkle;
        }

        private static readonly Color[] Palette = new Color[]
        {
            Color.FromRgb(34, 197, 94),   // PPL Emerald
            Color.FromRgb(250, 204, 21),  // Festive Gold
            Color.FromRgb(56, 189, 248),  // Frost Cyan
            Color.FromRgb(251, 113, 133), // Crimson Rose
            Color.FromRgb(192, 132, 252), // Amethyst Violet
            Color.FromRgb(110, 231, 183), // Mint Glow
            Color.FromRgb(254, 240, 138)  // Champagne Spark
        };

        private const int AlphaBuckets = 32;
        private static readonly SolidColorBrush[,] ColorBrushCache = new SolidColorBrush[Palette.Length, AlphaBuckets];
        private static readonly SolidColorBrush[] WhiteBrushCache = new SolidColorBrush[AlphaBuckets];
        private static readonly Pen[,,] PenCache = new Pen[Palette.Length, AlphaBuckets, 3];
        private static readonly double[] PenWidths = new double[] { 1.2, 1.8, 2.5 };

        static NewYearFireworksOverlay()
        {
            for (int a = 0; a < AlphaBuckets; a++)
            {
                byte alpha = (byte)Math.Min(255, (a * 255) / (AlphaBuckets - 1));
                SolidColorBrush wb = new SolidColorBrush(Color.FromArgb(alpha, 255, 255, 255));
                wb.Freeze();
                WhiteBrushCache[a] = wb;

                for (int c = 0; c < Palette.Length; c++)
                {
                    Color col = Palette[c];
                    SolidColorBrush cb = new SolidColorBrush(Color.FromArgb(alpha, col.R, col.G, col.B));
                    cb.Freeze();
                    ColorBrushCache[c, a] = cb;

                    for (int w = 0; w < PenWidths.Length; w++)
                    {
                        Pen p = new Pen(cb, PenWidths[w]);
                        p.StartLineCap = PenLineCap.Round;
                        p.EndLineCap = PenLineCap.Round;
                        p.Freeze();
                        PenCache[c, a, w] = p;
                    }
                }
            }
        }

        private static int ToAlphaBucket(byte alpha)
        {
            int idx = (alpha * (AlphaBuckets - 1) + 127) / 255;
            if (idx < 0) return 0;
            if (idx >= AlphaBuckets) return AlphaBuckets - 1;
            return idx;
        }

        private static int ToPenWidthBucket(double width)
        {
            if (width < 1.5) return 0;
            if (width < 2.15) return 1;
            return 2;
        }

        private readonly List<Rocket> rockets = new List<Rocket>();
        private readonly List<Spark> sparks = new List<Spark>();
        private readonly Random rng = new Random(20270101);
        private IntPtr rustFwHandle = IntPtr.Zero;
        private readonly double[] rustRocketsBuf = new double[NativeCore.FwMaxRockets * NativeCore.FwRocketStride];
        private readonly double[] rustSparksBuf = new double[NativeCore.FwMaxSparks * NativeCore.FwSparkStride];
        private int rustRocketCount;
        private int rustSparkCount;
        private bool isActive = false;
        private bool windowMinimized = false;
        private bool hookedRendering = false;
        private long lastTickUtc = 0;
        private double spawnCooldown = 0.0;
        private int sideToggle = 0;

        public NewYearFireworksOverlay()
        {
            IsHitTestVisible = false;
            Focusable = false;
            ClipToBounds = true;
            Visibility = Visibility.Collapsed;
            rustFwHandle = NativeCore.FwCreate(20270101UL);
            Unloaded += delegate
            {
                UnhookRendering();
                if (rustFwHandle != IntPtr.Zero)
                {
                    NativeCore.FwDestroy(rustFwHandle);
                    rustFwHandle = IntPtr.Zero;
                }
            };
        }

        public bool IsActive
        {
            get { return isActive; }
        }

        public void SetActive(bool active)
        {
            if (isActive == active) return;
            isActive = active;
            if (isActive)
            {
                Visibility = Visibility.Visible;
                lastTickUtc = DateTime.UtcNow.Ticks;
                spawnCooldown = 0.05;
                if (!windowMinimized) HookRendering();
                InvalidateVisual();
            }
            else
            {
                UnhookRendering();
                rockets.Clear();
                sparks.Clear();
                rustRocketCount = 0;
                rustSparkCount = 0;
                if (rustFwHandle != IntPtr.Zero) NativeCore.FwReset(rustFwHandle);
                Visibility = Visibility.Collapsed;
                InvalidateVisual();
            }
        }

        public void SetWindowMinimized(bool minimized)
        {
            if (windowMinimized == minimized) return;
            windowMinimized = minimized;
            if (windowMinimized)
            {
                UnhookRendering();
            }
            else if (isActive)
            {
                lastTickUtc = DateTime.UtcNow.Ticks;
                HookRendering();
            }
        }

        public void Stop()
        {
            SetActive(false);
        }

        /// <summary>
        /// Pre-steps deterministic animation frames so headless PNG renders show crisp
        /// rockets ascending and colorful bursts exploding on BOTH left and right sides.
        /// </summary>
        public void PreWarmForScreenshot(double width, double height)
        {
            if (width < 100) width = 1120;
            if (height < 100) height = 680;
            if (rustFwHandle != IntPtr.Zero)
            {
                NativeCore.FwPrewarm(rustFwHandle, width, height);
                NativeCore.FwStepAndPack(rustFwHandle, 0.0, width, height, rustRocketsBuf, rustSparksBuf, out rustRocketCount, out rustSparkCount);
                InvalidateVisual();
                return;
            }

            rockets.Clear();
            sparks.Clear();
            spawnCooldown = 0.0;
            sideToggle = 0;

            // Launch high + mid bursts cleanly on both left and right sides
            SpawnSideRocketExact(false, width, height, 0.14, 0.24, 1); // Left Gold burst
            SpawnSideRocketExact(true, width, height, 0.86, 0.22, 0);  // Right Emerald burst
            for (int i = 0; i < 48; i++)
            {
                StepSimulation(1.0 / 60.0, width, height);
            }
            // Second wave slightly lower/outer left & right
            SpawnSideRocketExact(false, width, height, 0.26, 0.36, 2); // Left Cyan burst
            SpawnSideRocketExact(true, width, height, 0.74, 0.34, 3);  // Right Rose burst
            for (int i = 0; i < 42; i++)
            {
                StepSimulation(1.0 / 60.0, width, height);
            }
            // Fresh rising rockets ascending from BOTH left and right bottom edges
            SpawnSideRocketExact(false, width, height, 0.12, 0.28, 0);
            SpawnSideRocketExact(true, width, height, 0.88, 0.26, 1);
            for (int i = 0; i < 20; i++)
            {
                StepSimulation(1.0 / 60.0, width, height);
            }
            InvalidateVisual();
        }

        private void HookRendering()
        {
            if (hookedRendering) return;
            hookedRendering = true;
            CompositionTarget.Rendering += OnCompositionTargetRendering;
        }

        private void UnhookRendering()
        {
            if (!hookedRendering) return;
            hookedRendering = false;
            CompositionTarget.Rendering -= OnCompositionTargetRendering;
        }

        private void OnCompositionTargetRendering(object sender, EventArgs e)
        {
            if (!isActive || Visibility != Visibility.Visible) return;
            long nowTicks = DateTime.UtcNow.Ticks;
            double dt = (lastTickUtc > 0) ? (nowTicks - lastTickUtc) / 10000000.0 : (1.0 / 60.0);
            lastTickUtc = nowTicks;
            if (dt < 0.001) return;
            if (dt > 0.05) dt = 0.05;

            double w = ActualWidth > 10 ? ActualWidth : 1120;
            double h = ActualHeight > 10 ? ActualHeight : 680;
            if (rustFwHandle != IntPtr.Zero)
            {
                NativeCore.FwStepAndPack(rustFwHandle, dt, w, h, rustRocketsBuf, rustSparksBuf, out rustRocketCount, out rustSparkCount);
            }
            else
            {
                StepSimulation(dt, w, h);
            }
            InvalidateVisual();
        }

        private void StepSimulation(double dt, double w, double h)
        {
            spawnCooldown -= dt;
            if (spawnCooldown <= 0.0)
            {
                if (rockets.Count < 8 && sparks.Count < 320)
                {
                    if (sideToggle % 3 == 0)
                    {
                        // Synchronized twin salvo from BOTH left and right sides
                        int cL = rng.Next(Palette.Length);
                        int cR = (cL + 1 + rng.Next(Palette.Length - 1)) % Palette.Length;
                        SpawnSideRocket(false, w, h, cL);
                        SpawnSideRocket(true, w, h, cR);
                    }
                    else
                    {
                        bool rightSide = (sideToggle % 2 == 1);
                        SpawnSideRocket(rightSide, w, h, rng.Next(Palette.Length));
                    }
                    sideToggle++;
                }
                spawnCooldown = 0.58 + rng.NextDouble() * 0.42;
            }

            // Update rockets
            for (int i = rockets.Count - 1; i >= 0; i--)
            {
                Rocket r = rockets[i];
                for (int t = r.TrailX.Length - 1; t > 0; t--)
                {
                    r.TrailX[t] = r.TrailX[t - 1];
                    r.TrailY[t] = r.TrailY[t - 1];
                }
                r.TrailX[0] = r.X;
                r.TrailY[0] = r.Y;
                if (r.TrailCount < r.TrailX.Length) r.TrailCount++;

                r.X += r.Vx * dt;
                r.Y += r.Vy * dt;
                r.Vy += 235.0 * dt; // gravity

                if (r.Y <= r.TargetY || r.Vy >= -35.0)
                {
                    ExplodeRocket(r);
                    rockets.RemoveAt(i);
                }
            }

            // Update sparks
            double drag = Math.Pow(0.976, dt * 60.0);
            for (int i = sparks.Count - 1; i >= 0; i--)
            {
                Spark sp = sparks[i];
                sp.PrevX = sp.X;
                sp.PrevY = sp.Y;
                sp.Vx *= drag;
                sp.Vy = sp.Vy * drag + 140.0 * dt;
                sp.X += sp.Vx * dt;
                sp.Y += sp.Vy * dt;
                sp.Life -= dt;
                if (sp.Life <= 0.0)
                {
                    sparks.RemoveAt(i);
                }
            }
        }

        private void SpawnSideRocket(bool fromRight, double w, double h, int colorIndex)
        {
            double targetXFrac = fromRight
                ? (0.72 + rng.NextDouble() * 0.22)
                : (0.06 + rng.NextDouble() * 0.22);
            double targetYFrac = 0.14 + rng.NextDouble() * 0.28;
            SpawnSideRocketExact(fromRight, w, h, targetXFrac, targetYFrac, colorIndex);
        }

        private void SpawnSideRocketExact(bool fromRight, double w, double h, double targetXFrac, double targetYFrac, int colorIndex)
        {
            Rocket r = new Rocket();
            // Launch directly from the left edge (1.5%-6% W) or right edge (94%-98.5% W)
            double startX = fromRight
                ? w * (0.94 + rng.NextDouble() * 0.045)
                : w * (0.015 + rng.NextDouble() * 0.045);
            double startY = h * (0.78 + rng.NextDouble() * 0.18);

            double targetX = w * targetXFrac;
            double targetY = h * targetYFrac;

            double flightTime = 0.58 + rng.NextDouble() * 0.20;
            r.X = startX;
            r.Y = startY;
            r.TargetY = targetY;
            r.Vx = (targetX - startX) / flightTime;
            r.Vy = (targetY - startY - 0.5 * 235.0 * flightTime * flightTime) / flightTime;
            r.ColorIndex = colorIndex % Palette.Length;
            r.TrailCount = 0;
            rockets.Add(r);
        }

        private void ExplodeRocket(Rocket r)
        {
            int count = 36 + rng.Next(12);
            int secondaryColor = (r.ColorIndex + 1 + rng.Next(2)) % Palette.Length;
            double baseSpeed = 165.0 + rng.NextDouble() * 75.0;

            for (int i = 0; i < count; i++)
            {
                double angle = (Math.PI * 2.0 * i) / count + (rng.NextDouble() - 0.5) * 0.22;
                // Layered inner, middle, and outer star rays (true starburst, never a hollow donut!)
                double tier = (i % 4 == 0) ? (0.30 + rng.NextDouble() * 0.28)
                    : ((i % 2 == 0) ? (0.65 + rng.NextDouble() * 0.30) : (0.95 + rng.NextDouble() * 0.42));
                double spd = baseSpeed * tier;
                Spark sp = new Spark();
                sp.X = r.X;
                sp.Y = r.Y;
                sp.PrevX = r.X;
                sp.PrevY = r.Y;
                sp.Vx = Math.Cos(angle) * spd;
                sp.Vy = Math.Sin(angle) * spd - 14.0;
                sp.MaxLife = 0.92 + rng.NextDouble() * 0.58;
                sp.Life = sp.MaxLife;
                sp.Size = (i % 4 == 0) ? 1.5 : (1.9 + rng.NextDouble() * 1.0);
                sp.ColorIndex = (i % 3 == 0) ? secondaryColor : r.ColorIndex;
                sp.Twinkle = (i % 2 == 0);
                sparks.Add(sp);
            }
        }

        protected override void OnRender(DrawingContext dc)
        {
            if (!isActive || windowMinimized) return;

            int rocketHaloBucket = ToAlphaBucket(95);
            int rocketHotBucket = ToAlphaBucket(240);

            // Fast zero-allocation SoA Rust particle render path
            if (rustFwHandle != IntPtr.Zero)
            {
                for (int i = 0; i < rustRocketCount; i++)
                {
                    int b = i * NativeCore.FwRocketStride;
                    double rx = rustRocketsBuf[b];
                    double ry = rustRocketsBuf[b + 1];
                    int ci = ((int)rustRocketsBuf[b + 2]) % Palette.Length;
                    if (ci < 0) ci = 0;
                    int tc = (int)rustRocketsBuf[b + 3];
                    if (tc > 10) tc = 10;

                    for (int t = 1; t < tc; t++)
                    {
                        double frac = 1.0 - ((double)t / tc);
                        byte a = (byte)(frac * 185);
                        if (a < 8) continue;
                        Pen pen = PenCache[ci, ToAlphaBucket(a), ToPenWidthBucket(1.2 + frac * 1.6)];
                        dc.DrawLine(
                            pen,
                            new Point(rustRocketsBuf[b + 4 + t - 1], rustRocketsBuf[b + 14 + t - 1]),
                            new Point(rustRocketsBuf[b + 4 + t], rustRocketsBuf[b + 14 + t])
                        );
                    }
                    dc.DrawEllipse(ColorBrushCache[ci, rocketHaloBucket], null, new Point(rx, ry), 5.0, 5.0);
                    dc.DrawEllipse(WhiteBrushCache[rocketHotBucket], null, new Point(rx, ry), 2.0, 2.0);
                }

                for (int i = 0; i < rustSparkCount; i++)
                {
                    int b = i * NativeCore.FwSparkStride;
                    double sx = rustSparksBuf[b];
                    double sy = rustSparksBuf[b + 1];
                    double px = rustSparksBuf[b + 2];
                    double py = rustSparksBuf[b + 3];
                    double life = rustSparksBuf[b + 4];
                    double maxLife = rustSparksBuf[b + 5];
                    double size = rustSparksBuf[b + 6];
                    int ci = ((int)rustSparksBuf[b + 7]) % Palette.Length;
                    if (ci < 0) ci = 0;
                    bool twinkle = rustSparksBuf[b + 8] > 0.5;

                    double ratio = maxLife > 0.0001 ? (life / maxLife) : 0.0;
                    if (ratio <= 0.01) continue;
                    double fade = Math.Pow(ratio, 1.45);
                    if (twinkle && ratio < 0.45 && (((int)(life * 30.0)) & 1) == 0)
                    {
                        fade *= 0.45;
                    }
                    byte coreA = (byte)Math.Min(255, Math.Max(0, (int)(fade * 235)));
                    byte haloA = (byte)Math.Min(255, Math.Max(0, (int)(fade * 64)));
                    byte trailA = (byte)Math.Min(255, Math.Max(0, (int)(fade * 190)));

                    if (trailA > 10)
                    {
                        double dx = sx - px;
                        double dy = sy - py;
                        Point tailPt = new Point(sx - dx * 5.4, sy - dy * 5.4);
                        Pen trailPen = PenCache[ci, ToAlphaBucket(trailA), ToPenWidthBucket(Math.Max(1.0, size * 0.72))];
                        dc.DrawLine(trailPen, tailPt, new Point(sx, sy));
                    }

                    Point center = new Point(sx, sy);
                    if (haloA > 6)
                    {
                        dc.DrawEllipse(ColorBrushCache[ci, ToAlphaBucket(haloA)], null, center, size * 2.2, size * 2.2);
                    }
                    if (coreA > 10)
                    {
                        dc.DrawEllipse(ColorBrushCache[ci, ToAlphaBucket(coreA)], null, center, size, size);
                        if (ratio > 0.45)
                        {
                            byte hotA = (byte)(coreA * 0.85);
                            dc.DrawEllipse(WhiteBrushCache[ToAlphaBucket(hotA)], null, center, size * 0.5, size * 0.5);
                        }
                    }
                }
                return;
            }

            // Draw rising rockets & luminous trails using pre-frozen brushes/pens (managed fallback)
            for (int i = 0; i < rockets.Count; i++)
            {
                Rocket r = rockets[i];
                int ci = r.ColorIndex;
                for (int t = 1; t < r.TrailCount; t++)
                {
                    double frac = 1.0 - ((double)t / r.TrailCount);
                    byte a = (byte)(frac * 185);
                    if (a < 8) continue;
                    Pen pen = PenCache[ci, ToAlphaBucket(a), ToPenWidthBucket(1.2 + frac * 1.6)];
                    dc.DrawLine(pen, new Point(r.TrailX[t - 1], r.TrailY[t - 1]), new Point(r.TrailX[t], r.TrailY[t]));
                }
                dc.DrawEllipse(ColorBrushCache[ci, rocketHaloBucket], null, new Point(r.X, r.Y), 5.0, 5.0);
                dc.DrawEllipse(WhiteBrushCache[rocketHotBucket], null, new Point(r.X, r.Y), 2.0, 2.0);
            }

            // Draw starburst sparks with sleek radial streaks + pinpoint glowing heads
            for (int i = 0; i < sparks.Count; i++)
            {
                Spark sp = sparks[i];
                double ratio = sp.Life / sp.MaxLife;
                if (ratio <= 0.01) continue;
                double fade = Math.Pow(ratio, 1.45);
                if (sp.Twinkle && ratio < 0.45 && (((int)(sp.Life * 30.0)) & 1) == 0)
                {
                    fade *= 0.45;
                }
                int ci = sp.ColorIndex;
                byte coreA = (byte)Math.Min(255, Math.Max(0, (int)(fade * 235)));
                byte haloA = (byte)Math.Min(255, Math.Max(0, (int)(fade * 64)));
                byte trailA = (byte)Math.Min(255, Math.Max(0, (int)(fade * 190)));

                if (trailA > 10)
                {
                    double dx = sp.X - sp.PrevX;
                    double dy = sp.Y - sp.PrevY;
                    Point tailPt = new Point(sp.X - dx * 5.4, sp.Y - dy * 5.4);
                    Pen trailPen = PenCache[ci, ToAlphaBucket(trailA), ToPenWidthBucket(Math.Max(1.0, sp.Size * 0.72))];
                    dc.DrawLine(trailPen, tailPt, new Point(sp.X, sp.Y));
                }

                Point center = new Point(sp.X, sp.Y);
                if (haloA > 6)
                {
                    dc.DrawEllipse(ColorBrushCache[ci, ToAlphaBucket(haloA)], null, center, sp.Size * 2.2, sp.Size * 2.2);
                }
                if (coreA > 10)
                {
                    dc.DrawEllipse(ColorBrushCache[ci, ToAlphaBucket(coreA)], null, center, sp.Size, sp.Size);
                    if (ratio > 0.45)
                    {
                        byte hotA = (byte)(coreA * 0.85);
                        dc.DrawEllipse(WhiteBrushCache[ToAlphaBucket(hotA)], null, center, sp.Size * 0.5, sp.Size * 0.5);
                    }
                }
            }
        }
    }
}
