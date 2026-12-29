using System;
using System.Collections;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Net.Sockets;
using System.Text;
using System.Threading.Tasks;

namespace PplLauncher
{
    public class ServerPingResult
    {
        public bool Online;
        public int PlayersOnline;
        public int PlayersMax;
        public int PingMs;
        public string VersionName = "";
        public string Motd = "";
        public string Error = "";
    }

    public enum PassState
    {
        Unknown,
        NotLoggedIn,
        NoLicense,
        ServerOffline,
        LicenseVerifiedCheckCabinet,
        RejectedByServer
    }

    public class PassCheckResult
    {
        public PassState State;
        public string Title = "";
        public string Detail = "";
    }

    public static class PepelandChecker
    {
        public const string ServerHost = "ru.play.pepeland.net";
        public const int ServerPort = 25565;

        public static Task<ServerPingResult> PingAsync()
        {
            return Task.Run(delegate { return PingInternal(ServerHost, ServerPort, 4500); });
        }

        private static ServerPingResult PingInternal(string host, int port, int timeoutMs)
        {
            ServerPingResult res = new ServerPingResult();

            // 1. Fast native Rust SLP client (non-leaking connect timeout + true 0x01 Ping/Pong RTT)
            if (NativeCore.IsAvailable)
            {
                string rustJson;
                int rustPingMs;
                int rustErr;
                if (NativeCore.TrySlpPing(host, port, timeoutMs, -1, out rustJson, out rustPingMs, out rustErr))
                {
                    PopulatePingResultFromJson(res, rustJson, rustPingMs);
                    return res;
                }
                if (rustErr == -2)
                {
                    res.Error = Lang.T("Не удалось разрешить адрес сервера", "Failed to resolve server host");
                    return res;
                }
                if (rustErr == -3)
                {
                    res.Error = Lang.T("Таймаут подключения", "Connection timeout");
                    return res;
                }
            }

            // 2. Managed fallback (with clean ConnectAsync timeout + true Ping/Pong RTT)
            Stopwatch sw = new Stopwatch();
            try
            {
                using (TcpClient client = new TcpClient())
                {
                    client.NoDelay = true;
                    client.ReceiveTimeout = timeoutMs;
                    client.SendTimeout = timeoutMs;
                    Task connectTask = client.ConnectAsync(host, port);
                    if (!connectTask.Wait(timeoutMs))
                    {
                        res.Error = Lang.T("Таймаут подключения", "Connection timeout");
                        return res;
                    }
                    if (!client.Connected)
                    {
                        res.Error = Lang.T("Сервер отклонил подключение", "Server refused connection");
                        return res;
                    }
                    NetworkStream ns = client.GetStream();

                    // Handshake packet (id=0x00, proto=-1 universal SLP, host, port, nextState=1)
                    MemoryStream hs = new MemoryStream();
                    WriteVarInt(hs, 0x00);
                    WriteVarInt(hs, -1);
                    WriteString(hs, host);
                    hs.WriteByte((byte)((port >> 8) & 0xFF));
                    hs.WriteByte((byte)(port & 0xFF));
                    WriteVarInt(hs, 1);
                    SendPacket(ns, hs.ToArray());

                    // Status request packet (id=0x00)
                    sw.Start();
                    SendPacket(ns, new byte[] { 0x00 });

                    int len = ReadVarInt(ns);
                    int pktId = ReadVarInt(ns);
                    if (len <= 0 || pktId != 0x00)
                    {
                        res.Error = Lang.T("Неверный ответ SLP", "Invalid SLP response");
                        return res;
                    }
                    string json = ReadString(ns);
                    sw.Stop();
                    int measuredMs = (int)sw.ElapsedMilliseconds;

                    // True SLP Ping/Pong RTT measurement (packet 0x01 + 8-byte payload)
                    try
                    {
                        client.ReceiveTimeout = Math.Min(timeoutMs, 1500);
                        byte[] pingPayload = new byte[9];
                        pingPayload[0] = 0x01;
                        long token = DateTime.UtcNow.Ticks;
                        for (int i = 0; i < 8; i++)
                        {
                            pingPayload[1 + i] = (byte)((token >> ((7 - i) * 8)) & 0xFF);
                        }
                        Stopwatch rttSw = Stopwatch.StartNew();
                        SendPacket(ns, pingPayload);
                        int rlen = ReadVarInt(ns);
                        int rid = ReadVarInt(ns);
                        if (rlen >= 9 && rid == 0x01)
                        {
                            byte[] pong = new byte[8];
                            int off = 0;
                            while (off < 8)
                            {
                                int n = ns.Read(pong, off, 8 - off);
                                if (n <= 0) break;
                                off += n;
                            }
                            if (off == 8)
                            {
                                rttSw.Stop();
                                measuredMs = (int)rttSw.ElapsedMilliseconds;
                            }
                        }
                    }
                    catch { }

                    PopulatePingResultFromJson(res, json, measuredMs);
                }
            }
            catch (AggregateException aex)
            {
                res.Online = false;
                res.Error = aex.InnerException != null ? aex.InnerException.Message : aex.Message;
            }
            catch (Exception ex)
            {
                res.Online = false;
                res.Error = ex.Message;
            }
            return res;
        }

        private static void PopulatePingResultFromJson(ServerPingResult res, string json, int pingMs)
        {
            IDictionary<string, object> obj = JsonUtil.ParseDict(json);
            res.Online = true;
            res.PingMs = pingMs;

            if (obj != null)
            {
                if (obj.ContainsKey("players"))
                {
                    IDictionary<string, object> pl = JsonUtil.AsDict(obj["players"]);
                    if (pl != null)
                    {
                        res.PlayersOnline = JsonUtil.GetInt(pl, "online", 0);
                        res.PlayersMax = JsonUtil.GetInt(pl, "max", 0);
                    }
                }
                if (obj.ContainsKey("version"))
                {
                    IDictionary<string, object> ver = JsonUtil.AsDict(obj["version"]);
                    if (ver != null)
                    {
                        res.VersionName = JsonUtil.GetStr(ver, "name", "");
                    }
                }
                if (obj.ContainsKey("description") && obj["description"] != null)
                {
                    res.Motd = ExtractText(obj["description"]);
                }
            }
        }

        public static Task<PassCheckResult> VerifyPassAsync(AuthAccount account, ServerPingResult ping)
        {
            return Task.Run(delegate
            {
                PassCheckResult r = new PassCheckResult();
                if (account == null || string.IsNullOrEmpty(account.Username))
                {
                    r.State = PassState.NotLoggedIn;
                    r.Title = Lang.T("Нужен вход Microsoft", "Microsoft login required");
                    r.Detail = Lang.T("PepeLand принимает только лицензионные аккаунты Java Edition.", "PepeLand requires a licensed Minecraft Java account.");
                    return r;
                }
                if (!account.HasJavaLicense)
                {
                    r.State = PassState.NoLicense;
                    r.Title = Lang.T("Нет лицензии Java Edition", "No Java Edition license");
                    r.Detail = Lang.T("Для проходки нужна официальная лицензия Minecraft: Java Edition.", "An official Minecraft: Java Edition license is required.");
                    return r;
                }
                if (ping == null || !ping.Online)
                {
                    r.State = PassState.ServerOffline;
                    r.Title = Lang.T("Сервер недоступен", "Server unreachable");
                    r.Detail = Lang.T("Не удалось пингануть ru.play.pepeland.net.", "Could not reach ru.play.pepeland.net.");
                    return r;
                }

                // Lightweight Login-Start probe: checks for immediate server disconnect (e.g. maintenance/version)
                string immediateKick = ProbeLoginStart(account.Username, account.Uuid);
                if (!string.IsNullOrEmpty(immediateKick))
                {
                    string lower = immediateKick.ToLowerInvariant();
                    if (lower.Contains("whitelist") || lower.Contains("проход") || lower.Contains("доступ") || lower.Contains("not allowed"))
                    {
                        r.State = PassState.RejectedByServer;
                        r.Title = Lang.T("Проходка не найдена", "Pass not found");
                        r.Detail = immediateKick;
                        return r;
                    }
                }

                r.State = PassState.LicenseVerifiedCheckCabinet;
                r.Title = Lang.T("Лицензия подтверждена", "License verified");
                r.Detail = Lang.T(
                    "Аккаунт " + account.Username + " с лицензией Java. Сервер онлайн (" + ping.PlayersOnline + " чел.). Точный статус проходки проверь в кабинете pepeland.net.",
                    "Java license verified for " + account.Username + ". Server online (" + ping.PlayersOnline + "). Confirm season pass in pepeland.net cabinet."
                );
                return r;
            });
        }

        private static string ProbeLoginStart(string username, string uuidStr)
        {
            try
            {
                using (TcpClient client = new TcpClient())
                {
                    client.NoDelay = true;
                    client.ReceiveTimeout = 2500;
                    client.SendTimeout = 2500;
                    Task connectTask = client.ConnectAsync(ServerHost, ServerPort);
                    if (!connectTask.Wait(2500) || !client.Connected) return null;
                    NetworkStream ns = client.GetStream();

                    // Handshake nextState = 2 (login)
                    MemoryStream hs = new MemoryStream();
                    WriteVarInt(hs, 0x00);
                    WriteVarInt(hs, 775);
                    WriteString(hs, ServerHost);
                    hs.WriteByte((byte)((ServerPort >> 8) & 0xFF));
                    hs.WriteByte((byte)(ServerPort & 0xFF));
                    WriteVarInt(hs, 2);
                    SendPacket(ns, hs.ToArray());

                    // Login Start (0x00): username + UUID (16 bytes)
                    MemoryStream ls = new MemoryStream();
                    WriteVarInt(ls, 0x00);
                    WriteString(ls, username);
                    Guid g = Guid.Empty;
                    try { if (!string.IsNullOrEmpty(uuidStr)) g = Guid.Parse(uuidStr); } catch { }
                    byte[] gb = g.ToByteArray();
                    // Convert .NET GUID mixed-endian to big-endian UUID bytes
                    byte[] be = new byte[16];
                    be[0] = gb[3]; be[1] = gb[2]; be[2] = gb[1]; be[3] = gb[0];
                    be[4] = gb[5]; be[5] = gb[4]; be[6] = gb[7]; be[7] = gb[6];
                    Array.Copy(gb, 8, be, 8, 8);
                    ls.Write(be, 0, 16);
                    SendPacket(ns, ls.ToArray());

                    int len = ReadVarInt(ns);
                    int pktId = ReadVarInt(ns);
                    if (len > 0 && pktId == 0x00)
                    {
                        string reasonJson = ReadString(ns);
                        object obj = JsonUtil.ParseAny(reasonJson);
                        return ExtractText(obj);
                    }
                    // 0x01 = Encryption Request (normal online-mode server waiting for signed session)
                    return null;
                }
            }
            catch { return null; }
        }

        private static string ExtractText(object obj)
        {
            if (obj == null) return "";
            if (obj is string) return (string)obj;

            IDictionary<string, object> d = JsonUtil.AsDict(obj);
            if (d != null)
            {
                StringBuilder sb = new StringBuilder();
                string text = JsonUtil.GetStr(d, "text", "");
                if (!string.IsNullOrEmpty(text))
                {
                    sb.Append(text);
                }
                if (d.ContainsKey("extra"))
                {
                    IList extra = JsonUtil.AsList(d["extra"]);
                    if (extra != null)
                    {
                        for (int i = 0; i < extra.Count; i++)
                        {
                            sb.Append(ExtractText(extra[i]));
                        }
                    }
                }
                if (sb.Length == 0)
                {
                    string translate = JsonUtil.GetStr(d, "translate", "");
                    if (!string.IsNullOrEmpty(translate))
                    {
                        sb.Append(translate);
                    }
                }
                return sb.ToString();
            }

            IList list = JsonUtil.AsList(obj);
            if (list != null)
            {
                StringBuilder sb = new StringBuilder();
                for (int i = 0; i < list.Count; i++)
                {
                    sb.Append(ExtractText(list[i]));
                }
                return sb.ToString();
            }

            return obj.ToString();
        }

        private static void SendPacket(NetworkStream ns, byte[] payload)
        {
            MemoryStream full = new MemoryStream();
            WriteVarInt(full, payload.Length);
            full.Write(payload, 0, payload.Length);
            byte[] data = full.ToArray();
            ns.Write(data, 0, data.Length);
            ns.Flush();
        }

        private static void WriteVarInt(Stream s, int value)
        {
            uint v = (uint)value;
            while (true)
            {
                if ((v & ~0x7Fu) == 0) { s.WriteByte((byte)v); return; }
                s.WriteByte((byte)((v & 0x7Fu) | 0x80u));
                v >>= 7;
            }
        }

        private static int ReadVarInt(Stream s)
        {
            int numRead = 0;
            int result = 0;
            byte read;
            do
            {
                int b = s.ReadByte();
                if (b < 0) throw new EndOfStreamException();
                read = (byte)b;
                int value = (read & 0x7F);
                result |= (value << (7 * numRead));
                numRead++;
                if (numRead > 5) throw new Exception("VarInt too big");
            } while ((read & 0x80) != 0);
            return result;
        }

        private static void WriteString(Stream s, string str)
        {
            byte[] b = Encoding.UTF8.GetBytes(str);
            WriteVarInt(s, b.Length);
            s.Write(b, 0, b.Length);
        }

        private static string ReadString(Stream s)
        {
            const int MaxSlpStringBytes = 1048576; // 1 MB hard cap against malformed/malicious server VarInt
            int len = ReadVarInt(s);
            if (len < 0 || len > MaxSlpStringBytes)
            {
                throw new InvalidDataException("Invalid SLP string length: " + len);
            }
            byte[] buf = new byte[len];
            int off = 0;
            while (off < len)
            {
                int n = s.Read(buf, off, len - off);
                if (n <= 0) throw new EndOfStreamException();
                off += n;
            }
            return Encoding.UTF8.GetString(buf);
        }
    }
}
