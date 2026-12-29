using System;
using System.Collections;
using System.Collections.Generic;
using System.Globalization;
using System.Web.Script.Serialization;

namespace PplLauncher
{
    public static class JsonUtil
    {
        private static JavaScriptSerializer CreateSerializer()
        {
            JavaScriptSerializer ser = new JavaScriptSerializer();
            ser.MaxJsonLength = int.MaxValue;
            return ser;
        }

        public static IDictionary<string, object> ParseDict(string json)
        {
            if (string.IsNullOrWhiteSpace(json)) return null;
            try
            {
                object obj = CreateSerializer().DeserializeObject(json);
                return obj as IDictionary<string, object>;
            }
            catch
            {
                return null;
            }
        }

        public static object ParseAny(string json)
        {
            if (string.IsNullOrWhiteSpace(json)) return null;
            try
            {
                return CreateSerializer().DeserializeObject(json);
            }
            catch
            {
                return null;
            }
        }

        public static T Deserialize<T>(string json)
        {
            if (string.IsNullOrWhiteSpace(json)) return default(T);
            try
            {
                return CreateSerializer().Deserialize<T>(json);
            }
            catch
            {
                return default(T);
            }
        }

        public static string Serialize(object obj)
        {
            return CreateSerializer().Serialize(obj);
        }

        public static IDictionary<string, object> AsDict(object o)
        {
            return o as IDictionary<string, object>;
        }

        public static IList AsList(object o)
        {
            if (o == null) return null;
            IList list = o as IList;
            if (list != null) return list;
            if (o is string || o is IDictionary || o is IDictionary<string, object>) return null;
            IEnumerable seq = o as IEnumerable;
            if (seq != null)
            {
                ArrayList arr = new ArrayList();
                foreach (object item in seq)
                {
                    arr.Add(item);
                }
                return arr;
            }
            return null;
        }

        public static string GetStr(IDictionary<string, object> d, string key, string def = "")
        {
            if (d == null || string.IsNullOrEmpty(key) || !d.ContainsKey(key) || d[key] == null)
            {
                return def;
            }
            return d[key].ToString();
        }

        public static int GetInt(IDictionary<string, object> d, string key, int def = 0)
        {
            if (d == null || string.IsNullOrEmpty(key) || !d.ContainsKey(key) || d[key] == null)
            {
                return def;
            }
            object v = d[key];
            if (v is int) return (int)v;
            try
            {
                return Convert.ToInt32(v, CultureInfo.InvariantCulture);
            }
            catch
            {
                return def;
            }
        }

        public static long GetLong(IDictionary<string, object> d, string key, long def = 0)
        {
            if (d == null || string.IsNullOrEmpty(key) || !d.ContainsKey(key) || d[key] == null)
            {
                return def;
            }
            object v = d[key];
            if (v is long) return (long)v;
            if (v is int) return (long)(int)v;
            try
            {
                return Convert.ToInt64(v, CultureInfo.InvariantCulture);
            }
            catch
            {
                return def;
            }
        }

        public static bool GetBool(IDictionary<string, object> d, string key, bool def = false)
        {
            if (d == null || string.IsNullOrEmpty(key) || !d.ContainsKey(key) || d[key] == null)
            {
                return def;
            }
            object v = d[key];
            if (v is bool) return (bool)v;
            bool parsed;
            if (bool.TryParse(v.ToString(), out parsed)) return parsed;
            try
            {
                return Convert.ToInt32(v, CultureInfo.InvariantCulture) != 0;
            }
            catch
            {
                return def;
            }
        }
    }
}
