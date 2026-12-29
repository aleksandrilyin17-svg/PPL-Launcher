using System;
using System.Globalization;

namespace PplLauncher
{
    /// <summary>
    /// Time authority for the time-locked Advent Calendar (Dec 1 - Jan 10),
    /// automatic 2026 -> 2027 New Year rollover, and New Year fireworks window.
    /// Defaults strictly to local system DateTime.Now; supports --simulate-date for test renders.
    /// </summary>
    public static class HolidayClock
    {
        private static bool simulated = false;
        private static DateTime simBaseLocal = DateTime.MinValue;
        private static DateTime simAnchorUtc = DateTime.MinValue;

        public static bool IsSimulated
        {
            get { return simulated; }
        }

        public static void SetSimulatedDate(DateTime localTime)
        {
            simBaseLocal = localTime;
            simAnchorUtc = DateTime.UtcNow;
            simulated = true;
        }

        public static void ClearSimulation()
        {
            simulated = false;
            simBaseLocal = DateTime.MinValue;
            simAnchorUtc = DateTime.MinValue;
        }

        public static bool TryParseAndSetSimulatedDate(string raw)
        {
            if (string.IsNullOrWhiteSpace(raw)) return false;
            string s = raw.Trim();
            string[] formats = new string[]
            {
                "yyyy-MM-ddTHH:mm:ss",
                "yyyy-MM-dd HH:mm:ss",
                "yyyy-MM-ddTHH:mm",
                "yyyy-MM-dd HH:mm",
                "yyyy-MM-dd"
            };
            DateTime parsed;
            if (DateTime.TryParseExact(s, formats, CultureInfo.InvariantCulture, DateTimeStyles.None, out parsed))
            {
                SetSimulatedDate(parsed);
                return true;
            }
            if (DateTime.TryParse(s, CultureInfo.InvariantCulture, DateTimeStyles.None, out parsed))
            {
                SetSimulatedDate(parsed);
                return true;
            }
            return false;
        }

        public static DateTime Now
        {
            get
            {
                if (simulated)
                {
                    return simBaseLocal + (DateTime.UtcNow - simAnchorUtc);
                }
                return DateTime.Now;
            }
        }

        /// <summary>
        /// Maps December -> current year (e.g. 2026), January/February -> previous year (2026),
        /// so Dec 1..31 (2026) and Jan 1..10 (2027) belong to the exact same Advent season.
        /// </summary>
        public static int GetSeasonStartYear(DateTime now)
        {
            if (now.Month >= 11) return now.Year;
            if (now.Month <= 2) return now.Year - 1;
            return now.Year;
        }

        public static DateTime GetAdventDayDate(int day, DateTime now)
        {
            int sy = GetSeasonStartYear(now);
            if (day <= 1) return new DateTime(sy, 12, 1);
            if (day <= 31) return new DateTime(sy, 12, day);
            int jan = day - 31;
            if (jan > 31) jan = 31;
            return new DateTime(sy + 1, 1, jan);
        }

        public static DateTime GetAdventDayDate(int day)
        {
            return GetAdventDayDate(day, Now);
        }

        public static bool IsAdventUnlocked(int day, DateTime now)
        {
            if (day < 1) return false;
            DateTime unlockDate = GetAdventDayDate(day, now);
            return now.Date >= unlockDate.Date;
        }

        public static bool IsAdventUnlocked(int day)
        {
            return IsAdventUnlocked(day, Now);
        }

        public static bool IsAdventToday(int day, DateTime now)
        {
            if (day < 1) return false;
            DateTime unlockDate = GetAdventDayDate(day, now);
            return now.Date == unlockDate.Date;
        }

        public static bool IsAdventToday(int day)
        {
            return IsAdventToday(day, Now);
        }

        public static int GetCurrentAdventDay(int maxDay)
        {
            DateTime now = Now;
            int latest = 1;
            for (int d = 1; d <= maxDay; d++)
            {
                if (IsAdventUnlocked(d, now)) latest = d;
            }
            return latest;
        }

        public static TimeSpan TimeUntilAdventDay(int day, DateTime now)
        {
            DateTime target = GetAdventDayDate(day, now);
            TimeSpan diff = target - now;
            return diff > TimeSpan.Zero ? diff : TimeSpan.Zero;
        }

        public static TimeSpan TimeUntilAdventDay(int day)
        {
            return TimeUntilAdventDay(day, Now);
        }

        public static int GetNextLockedAdventDay(int maxDay)
        {
            DateTime now = Now;
            for (int d = 1; d <= maxDay; d++)
            {
                if (!IsAdventUnlocked(d, now)) return d;
            }
            return -1;
        }

        /// <summary>
        /// Big year number displayed across the launcher: 2026 until Dec 31 23:59:59,
        /// automatically switches to 2027 at 2027-01-01 00:00:00 (and tracks future years too).
        /// </summary>
        public static int DisplayYear
        {
            get { return Now.Year; }
        }

        public static int NextYearTarget
        {
            get { return GetSeasonStartYear(Now) + 1; }
        }

        /// <summary>
        /// True from Jan 1 00:00:00 through Jan 10 23:59:59 of the New Year (2027+):
        /// activates festive 2027 styling and continuous left+right fireworks.
        /// </summary>
        public static bool IsNewYearCelebration
        {
            get
            {
                DateTime n = Now;
                return n.Year >= 2027 && n.Month == 1 && n.Day >= 1 && n.Day <= 10;
            }
        }

        public static TimeSpan TimeUntilNewYear
        {
            get
            {
                DateTime n = Now;
                DateTime target = new DateTime(GetSeasonStartYear(n) + 1, 1, 1, 0, 0, 0);
                TimeSpan diff = target - n;
                return diff > TimeSpan.Zero ? diff : TimeSpan.Zero;
            }
        }

        public static string FormatCountdown(TimeSpan ts, bool isRu)
        {
            if (ts <= TimeSpan.Zero) return "00:00:00";
            int totalDays = (int)ts.TotalDays;
            string hms = string.Format(CultureInfo.InvariantCulture, "{0:00}:{1:00}:{2:00}", ts.Hours, ts.Minutes, ts.Seconds);
            if (totalDays > 0)
            {
                return totalDays + (isRu ? " д " : "d ") + hms;
            }
            return hms;
        }
    }
}
